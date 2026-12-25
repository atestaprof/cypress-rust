//! Pure-Rust JESD3-C JEDEC fuse-map generator and deterministic two-phase pin fitter.
//!
//! Operates entirely in memory with deterministic `BTreeMap`/`BTreeSet` structures
//! and no OS/file access, making it 100% compatible with `wasm32-unknown-unknown`.

use core::fmt;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use crate::cube::Part;
pub use crate::device::{DeviceConfig, Gal16V8Mode, PinRole, TargetDevice};
use crate::pla::Pla;
use crate::prs_to_pla::normalize_pin_signal_name;

/// ASCII Start-of-Text (`0x02`) opening a JEDEC JESD3-C transmission.
pub const STX: char = '\x02';

/// ASCII End-of-Text (`0x03`) closing the JEDEC body before the transmission checksum.
pub const ETX: char = '\x03';

/// Errors produced when configuring a target PLD, fitting pins, or translating a [`Pla`] to JEDEC.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JedecError {
    /// The requested device name is not supported yet.
    UnsupportedDevice(String),
    /// The PLA has more inputs than the target device supports.
    TooManyInputs { pla_inputs: usize, max_inputs: usize },
    /// The PLA has more outputs than the target device supports.
    TooManyOutputs { pla_outputs: usize, max_outputs: usize },
    /// An output requires more product terms than its assigned macrocell provides.
    TooManyProductTerms {
        output: usize,
        required: usize,
        available: usize,
    },
    /// A fuse block exceeds the device's total fuse count.
    FuseOutOfRange { addr: usize, len: usize, total_fuses: usize },
    /// A physical pin number is `0` or greater than the package pin count.
    PinOutOfRange { signal: String, pin: usize, max_pin: usize },
    /// A signal was assigned to a power (`VCC`/`GND`) or unconnected (`NC`) pin.
    ReservedPowerPin { signal: String, pin: usize, kind: &'static str },
    /// A signal was assigned to a pin that cannot act as an input in the active device mode.
    InvalidPinForInput { signal: String, pin: usize },
    /// A signal was assigned to a pin that has no output macrocell.
    InvalidPinForOutput { signal: String, pin: usize },
    /// A sequential clock signal was assigned outside the device's dedicated clock pins.
    InvalidClockPin {
        signal: String,
        pin: usize,
        allowed: String,
    },
    /// A dedicated `/OE` signal in GAL16V8 Registered mode was assigned outside Pin 11.
    InvalidOePin {
        signal: String,
        pin: usize,
        expected: usize,
    },
    /// A registered output `<q>.d` and its feedback input `<q>` were constrained to different pins.
    FeedbackPinMismatch {
        signal: String,
        input_pin: usize,
        output_pin: usize,
    },
    /// Two signals were assigned to the same physical pin (other than a `<q>` / `<q>.d` feedback pair).
    DuplicatePinAssignment { pin: usize, first: String, second: String },
    /// No compatible free pin remained during deterministic auto-assignment.
    NoAvailablePin { signal: String, role: &'static str },
    /// Could not route all inputs in a CY37032 LAB through its 39 PIM channels without conflict.
    PimRoutingConflict { lab: usize, pin: usize },
    /// Failed to parse the JSON pin-mapping payload.
    InvalidPinMapJson(String),
}

impl fmt::Display for JedecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JedecError::UnsupportedDevice(name) => {
                write!(
                    f,
                    "unsupported target device {name:?} (supported: GAL16V8, GAL22V10, CY37032VP44)"
                )
            }
            JedecError::TooManyInputs {
                pla_inputs,
                max_inputs,
            } => write!(
                f,
                "PLA has {pla_inputs} inputs, but device supports at most {max_inputs}"
            ),
            JedecError::TooManyOutputs {
                pla_outputs,
                max_outputs,
            } => write!(
                f,
                "PLA has {pla_outputs} outputs, but device supports at most {max_outputs}"
            ),
            JedecError::TooManyProductTerms {
                output,
                required,
                available,
            } => write!(
                f,
                "output {output} needs {required} product terms, but macrocell only has {available}"
            ),
            JedecError::FuseOutOfRange {
                addr,
                len,
                total_fuses,
            } => write!(
                f,
                "fuse block at L{addr:04} (len {len}) exceeds total fuses ({total_fuses})"
            ),
            JedecError::PinOutOfRange {
                signal,
                pin,
                max_pin,
            } => write!(
                f,
                "pin {pin} for signal {signal:?} is out of range (valid: 1..={max_pin})"
            ),
            JedecError::ReservedPowerPin { signal, pin, kind } => write!(
                f,
                "pin {pin} is reserved as {kind} and cannot be assigned to signal {signal:?}"
            ),
            JedecError::InvalidPinForInput { signal, pin } => write!(
                f,
                "pin {pin} cannot be used as an input for signal {signal:?}"
            ),
            JedecError::InvalidPinForOutput { signal, pin } => write!(
                f,
                "pin {pin} has no output macrocell for signal {signal:?}"
            ),
            JedecError::InvalidClockPin {
                signal,
                pin,
                allowed,
            } => write!(
                f,
                "clock signal {signal:?} cannot be placed on pin {pin}; dedicated clock pins: {allowed}"
            ),
            JedecError::InvalidOePin {
                signal,
                pin,
                expected,
            } => write!(
                f,
                "dedicated /OE signal {signal:?} must be placed on pin {expected} (got pin {pin})"
            ),
            JedecError::FeedbackPinMismatch {
                signal,
                input_pin,
                output_pin,
            } => write!(
                f,
                "registered feedback signal {signal:?} is pinned to {input_pin}, but {signal}.d is pinned to {output_pin}; both must share one I/O pin"
            ),
            JedecError::DuplicatePinAssignment { pin, first, second } => write!(
                f,
                "physical pin {pin} is assigned to both {first:?} and {second:?}"
            ),
            JedecError::NoAvailablePin { signal, role } => write!(
                f,
                "no compatible free pin available for {role} signal {signal:?}"
            ),
            JedecError::PimRoutingConflict { lab, pin } => write!(
                f,
                "CY37032 LAB {lab}: unable to route input pin {pin} through the PIM interconnect"
            ),
            JedecError::InvalidPinMapJson(msg) => write!(f, "invalid pin_map JSON: {msg}"),
        }
    }
}

impl std::error::Error for JedecError {}

/// Fully validated, deterministic physical pin placement produced before fuse emission.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinPlacement {
    pub gal16v8_mode: Gal16V8Mode,
    pub is_sequential: bool,
    pub clock_signal: Option<(String, usize)>,
    pub oe_signal: Option<(String, usize)>,
    pub input_pins: Vec<usize>,
    pub input_cols: Vec<usize>,
    pub input_is_reg_fb: Vec<bool>,
    pub output_pins: Vec<usize>,
    pub output_olmcs: Vec<usize>,
    pub output_is_registered: Vec<bool>,
    /// Signals (normalized lowercase) whose pin was locked explicitly by `pin_mapping`.
    pub locked_signals: BTreeSet<String>,
    /// Complete deterministic signal -> 1-based physical pin map.
    pub pin_assignments: BTreeMap<String, usize>,
}

/// A single `*L<addr> <bits>` fuse-programming block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FuseBlock {
    /// Starting decimal fuse address.
    pub address: usize,
    /// Fuse bits (`false` = `'0'`, `true` = `'1'`).
    pub bits: Vec<bool>,
}

/// In-memory representation of a JESD3-C JEDEC file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JedecFile {
    /// Header title placed immediately after STX (`\x02`).
    pub header: String,
    /// `NOTE ...` metadata lines.
    pub notes: Vec<String>,
    /// Package pin count (`*QP<pins>`).
    pub pins: usize,
    /// Total fuse count (`*QF<total_fuses>`).
    pub total_fuses: usize,
    /// Default fuse state (`*F0` or `*F1`).
    pub default_fuse: bool,
    /// Programmed fuse blocks (`*L<addr> <bits>`).
    pub blocks: Vec<FuseBlock>,
}

impl JedecFile {
    /// Create a new [`JedecFile`] with default fuse state `0` (`*F0`).
    pub fn new(header: impl Into<String>, pins: usize, total_fuses: usize) -> Self {
        Self {
            header: header.into(),
            notes: Vec::new(),
            pins,
            total_fuses,
            default_fuse: false,
            blocks: Vec::new(),
        }
    }

    /// Add a `NOTE <text>` metadata line.
    pub fn add_note(&mut self, note: impl Into<String>) {
        self.notes.push(note.into());
    }

    /// Append a `*L<address> <bits>` block, validating bounds against `total_fuses`.
    pub fn add_block(&mut self, address: usize, bits: Vec<bool>) -> Result<(), JedecError> {
        if address.saturating_add(bits.len()) > self.total_fuses {
            return Err(JedecError::FuseOutOfRange {
                addr: address,
                len: bits.len(),
                total_fuses: self.total_fuses,
            });
        }
        self.blocks.push(FuseBlock { address, bits });
        Ok(())
    }

    /// Compute the 16-bit JESD3-C fuse checksum over the full fuse array (8 fuses per byte, LSB first).
    pub fn fuse_checksum(&self) -> u16 {
        let num_bytes = self.total_fuses.div_ceil(8);
        let mut bytes = vec![if self.default_fuse { 0xFFu8 } else { 0x00u8 }; num_bytes];
        let rem = self.total_fuses % 8;
        if self.default_fuse && rem != 0 && num_bytes > 0 {
            // Unused padding bits beyond `total_fuses` in the final byte are always 0 per JESD3-C.
            bytes[num_bytes - 1] = (1u8 << rem) - 1;
        }

        for block in &self.blocks {
            for (offset, &bit) in block.bits.iter().enumerate() {
                let fuse_idx = block.address + offset;
                if fuse_idx < self.total_fuses {
                    let byte_idx = fuse_idx / 8;
                    let bit_idx = fuse_idx % 8;
                    if bit {
                        bytes[byte_idx] |= 1 << bit_idx;
                    } else {
                        bytes[byte_idx] &= !(1 << bit_idx);
                    }
                }
            }
        }

        bytes
            .into_iter()
            .fold(0u16, |acc, b| acc.wrapping_add(b as u16))
    }

    /// Compute the strict 16-bit JESD3-C transmission checksum:
    /// unsigned 16-bit sum (modulo 65536) of all ASCII byte values from STX (`\x02`)
    /// through ETX (`\x03`) inclusive.
    pub fn transmission_checksum(body_with_stx_etx: &str) -> u16 {
        body_with_stx_etx
            .as_bytes()
            .iter()
            .fold(0u16, |acc, &b| acc.wrapping_add(b as u16))
    }

    /// Format the complete JESD3-C JEDEC file string, including `\x02`, `*QP`, `*QF`,
    /// `*F0`/`*F1`, `*L` blocks, fuse checksum `*C`, `\x03`, and the 4-hex-digit
    /// 16-bit transmission checksum.
    pub fn to_jedec_string(&self) -> String {
        let mut body = String::new();
        body.push(STX);
        body.push_str(&self.header);
        body.push_str("*\n");

        for note in &self.notes {
            body.push_str("NOTE ");
            body.push_str(note);
            body.push_str("*\n");
        }

        body.push_str(&format!("*QP{}*\n", self.pins));
        body.push_str(&format!("*QF{}*\n", self.total_fuses));
        body.push_str(if self.default_fuse { "*F1*\n" } else { "*F0*\n" });

        let addr_width = self.total_fuses.saturating_sub(1).to_string().len().max(4);
        for block in &self.blocks {
            body.push_str(&format!("*L{:0width$} ", block.address, width = addr_width));
            for &bit in &block.bits {
                body.push(if bit { '1' } else { '0' });
            }
            body.push_str("*\n");
        }

        let fuse_csum = self.fuse_checksum();
        body.push_str(&format!("*C{:04X}*\n", fuse_csum));
        body.push(ETX);

        let tx_csum = Self::transmission_checksum(&body);
        body.push_str(&format!("{tx_csum:04X}\n"));
        body
    }
}

impl fmt::Display for JedecFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_jedec_string())
    }
}

/// Parse a flat JSON object mapping signal names to 1-based physical pin numbers,
/// e.g. `{"clk": 1, "en": 4, "y": 22}`, returning a deterministic `BTreeMap`.
///
/// Returns `Ok(None)` for empty or `"null"` inputs.
pub fn parse_pin_map_json(json: &str) -> Result<Option<BTreeMap<String, usize>>, JedecError> {
    let trimmed = json.trim();
    if trimmed.is_empty() || trimmed == "null" {
        return Ok(None);
    }
    let bytes = trimmed.as_bytes();
    let mut pos = 0usize;

    let skip_ws = |p: &mut usize| {
        while *p < bytes.len() && bytes[*p].is_ascii_whitespace() {
            *p += 1;
        }
    };

    skip_ws(&mut pos);
    if bytes.get(pos) != Some(&b'{') {
        return Err(JedecError::InvalidPinMapJson("expected '{'".to_string()));
    }
    pos += 1;

    let mut map = BTreeMap::new();
    skip_ws(&mut pos);
    if bytes.get(pos) == Some(&b'}') {
        pos += 1;
        skip_ws(&mut pos);
        if pos != bytes.len() {
            return Err(JedecError::InvalidPinMapJson(
                "trailing characters after '}'".to_string(),
            ));
        }
        return Ok(Some(map));
    }

    loop {
        skip_ws(&mut pos);
        if bytes.get(pos) != Some(&b'"') {
            return Err(JedecError::InvalidPinMapJson(
                "expected string key".to_string(),
            ));
        }
        pos += 1;
        let mut key = String::new();
        let mut closed = false;
        while pos < bytes.len() {
            let b = bytes[pos];
            pos += 1;
            if b == b'"' {
                closed = true;
                break;
            }
            if b == b'\\' {
                if pos >= bytes.len() {
                    return Err(JedecError::InvalidPinMapJson(
                        "unterminated escape".to_string(),
                    ));
                }
                let esc = bytes[pos];
                pos += 1;
                match esc {
                    b'"' => key.push('"'),
                    b'\\' => key.push('\\'),
                    b'/' => key.push('/'),
                    b'n' => key.push('\n'),
                    b'r' => key.push('\r'),
                    b't' => key.push('\t'),
                    other => key.push(other as char),
                }
            } else {
                key.push(b as char);
            }
        }
        if !closed {
            return Err(JedecError::InvalidPinMapJson(
                "unterminated string key".to_string(),
            ));
        }

        skip_ws(&mut pos);
        if bytes.get(pos) != Some(&b':') {
            return Err(JedecError::InvalidPinMapJson(format!(
                "expected ':' after key {key:?}"
            )));
        }
        pos += 1;

        skip_ws(&mut pos);
        let num_start = pos;
        while pos < bytes.len() && bytes[pos].is_ascii_digit() {
            pos += 1;
        }
        if pos == num_start {
            return Err(JedecError::InvalidPinMapJson(format!(
                "expected pin integer for {key:?}"
            )));
        }
        let pin_str = std::str::from_utf8(&bytes[num_start..pos])
            .map_err(|e| JedecError::InvalidPinMapJson(e.to_string()))?;
        let pin: usize = pin_str
            .parse()
            .map_err(|_| JedecError::InvalidPinMapJson(format!("invalid pin {pin_str:?}")))?;
        map.insert(key, pin);

        skip_ws(&mut pos);
        match bytes.get(pos) {
            Some(&b',') => pos += 1,
            Some(&b'}') => {
                pos += 1;
                break;
            }
            _ => {
                return Err(JedecError::InvalidPinMapJson(
                    "expected ',' or '}'".to_string(),
                ));
            }
        }
    }

    skip_ws(&mut pos);
    if pos != bytes.len() {
        return Err(JedecError::InvalidPinMapJson(
            "trailing characters after '}'".to_string(),
        ));
    }
    Ok(Some(map))
}

/// Parse a JSON array of strings (e.g. `["clk"]`), returning an empty vec for blank/`"null"` input.
pub fn parse_string_array_json(json: &str) -> Result<Vec<String>, JedecError> {
    let trimmed = json.trim();
    if trimmed.is_empty() || trimmed == "null" {
        return Ok(Vec::new());
    }
    let bytes = trimmed.as_bytes();
    let mut pos = 0usize;
    let skip_ws = |p: &mut usize| {
        while *p < bytes.len() && bytes[*p].is_ascii_whitespace() {
            *p += 1;
        }
    };
    skip_ws(&mut pos);
    if bytes.get(pos) != Some(&b'[') {
        return Err(JedecError::InvalidPinMapJson("expected '['".to_string()));
    }
    pos += 1;
    let mut out = Vec::new();
    skip_ws(&mut pos);
    if bytes.get(pos) == Some(&b']') {
        return Ok(out);
    }
    loop {
        skip_ws(&mut pos);
        if bytes.get(pos) != Some(&b'"') {
            return Err(JedecError::InvalidPinMapJson(
                "expected string item".to_string(),
            ));
        }
        pos += 1;
        let mut s = String::new();
        let mut closed = false;
        while pos < bytes.len() {
            let b = bytes[pos];
            pos += 1;
            if b == b'"' {
                closed = true;
                break;
            }
            if b == b'\\' {
                if pos >= bytes.len() {
                    return Err(JedecError::InvalidPinMapJson(
                        "unterminated escape".to_string(),
                    ));
                }
                let esc = bytes[pos];
                pos += 1;
                s.push(esc as char);
            } else {
                s.push(b as char);
            }
        }
        if !closed {
            return Err(JedecError::InvalidPinMapJson(
                "unterminated string item".to_string(),
            ));
        }
        out.push(s);
        skip_ws(&mut pos);
        match bytes.get(pos) {
            Some(&b',') => pos += 1,
            Some(&b']') => break,
            _ => {
                return Err(JedecError::InvalidPinMapJson(
                    "expected ',' or ']'".to_string(),
                ));
            }
        }
    }
    Ok(out)
}

fn is_clock_name(norm: &str) -> bool {
    matches!(norm, "clk" | "clock")
}

fn is_oe_name(norm: &str) -> bool {
    matches!(norm, "oe" | "noe" | "/oe" | "oe_n" | "n_oe")
}

fn strip_reg_suffix(norm: &str) -> Option<&str> {
    norm.strip_suffix(".d")
}

fn input_label(pla: &Pla, idx: usize) -> String {
    pla.input_labels
        .as_ref()
        .and_then(|v| v.get(idx))
        .cloned()
        .unwrap_or_else(|| format!("in{idx}"))
}

fn output_label(pla: &Pla, idx: usize) -> String {
    pla.output_labels
        .as_ref()
        .and_then(|v| v.get(idx))
        .cloned()
        .unwrap_or_else(|| format!("out{idx}"))
}

fn validate_pin_bounds_and_power(
    config: &DeviceConfig,
    mode: Gal16V8Mode,
    signal: &str,
    pin: usize,
) -> Result<PinRole, JedecError> {
    let Some(role) = config.pin_role(pin, mode) else {
        return Err(JedecError::PinOutOfRange {
            signal: signal.to_string(),
            pin,
            max_pin: config.package_pins,
        });
    };
    if let Some(kind) = role.as_power_or_nc_label() {
        return Err(JedecError::ReservedPowerPin {
            signal: signal.to_string(),
            pin,
            kind,
        });
    }
    Ok(role)
}

fn format_pin_list(pins: &[usize]) -> String {
    pins.iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Deterministic three-step pin assignment engine:
/// - **Step A (Dedicated pins & hard constraints):** Detect sequential mode, lock global
///   `CLK`, GAL16V8 Registered `/OE`, and all explicit `pin_mapping` constraints.
/// - **Step B (Strict validation):** Reject out-of-range pins, `VCC`/`GND`/`NC`, incompatible
///   pin directions, clocks outside dedicated pins, `/OE` outside pin 11, cross-direction
///   collisions, and mismatched `<q>` / `<q>.d` feedback pairs.
/// - **Step C (Deterministic auto-assignment):** Assign remaining outputs (best-fit by PT count
///   on GAL22V10) and remaining inputs (dedicated pins before I/O pins) in deterministic order.
pub fn resolve_pin_placement(
    pla: &Pla,
    config: &DeviceConfig,
    pin_mapping: Option<&BTreeMap<String, usize>>,
    explicit_clocks: &[String],
) -> Result<PinPlacement, JedecError> {
    if pla.nin > config.max_inputs {
        return Err(JedecError::TooManyInputs {
            pla_inputs: pla.nin,
            max_inputs: config.max_inputs,
        });
    }
    if pla.nout > config.max_outputs {
        return Err(JedecError::TooManyOutputs {
            pla_outputs: pla.nout,
            max_outputs: config.max_outputs,
        });
    }

    let in_labels: Vec<String> = (0..pla.nin).map(|i| input_label(pla, i)).collect();
    let in_norms: Vec<String> = in_labels
        .iter()
        .map(|s| normalize_pin_signal_name(s))
        .collect();
    let out_labels: Vec<String> = (0..pla.nout).map(|o| output_label(pla, o)).collect();
    let out_norms: Vec<String> = out_labels
        .iter()
        .map(|s| normalize_pin_signal_name(s))
        .collect();

    let output_is_registered: Vec<bool> = out_norms
        .iter()
        .map(|s| strip_reg_suffix(s).is_some())
        .collect();
    let explicit_clk_norms: BTreeSet<String> = explicit_clocks
        .iter()
        .map(|s| normalize_pin_signal_name(s))
        .filter(|s| !s.is_empty())
        .collect();
    let is_sequential =
        output_is_registered.iter().any(|&r| r) || !explicit_clk_norms.is_empty();
    let gal16v8_mode = if is_sequential {
        Gal16V8Mode::Registered
    } else {
        Gal16V8Mode::Simple
    };

    // Normalize user-provided pin_mapping keys deterministically.
    let mut norm_map: BTreeMap<String, usize> = BTreeMap::new();
    if let Some(raw_map) = pin_mapping {
        for (raw_k, &pin) in raw_map {
            let norm_k = normalize_pin_signal_name(raw_k);
            if norm_k.is_empty() {
                continue;
            }
            if let Some(&prev_pin) = norm_map.get(&norm_k) {
                if prev_pin != pin {
                    return Err(JedecError::DuplicatePinAssignment {
                        pin,
                        first: norm_k.clone(),
                        second: raw_k.clone(),
                    });
                }
            }
            norm_map.insert(norm_k, pin);
        }
    }

    // Link registered feedback pairs: `<base>` in `.ilb` <-> `<base>.d` in `.ob`.
    let mut input_is_reg_fb = vec![false; pla.nin];
    let mut out_fb_input: Vec<Option<usize>> = vec![None; pla.nout];
    for (out_idx, out_norm) in out_norms.iter().enumerate() {
        if let Some(base) = strip_reg_suffix(out_norm) {
            if let Some(in_idx) = in_norms.iter().position(|n| n == base) {
                input_is_reg_fb[in_idx] = true;
                out_fb_input[out_idx] = Some(in_idx);
            }
        }
    }

    let mut occupied_pins: BTreeMap<usize, String> = BTreeMap::new();
    let mut locked_signals: BTreeSet<String> = BTreeSet::new();
    let mut consumed_keys: BTreeSet<String> = BTreeSet::new();
    let mut pin_assignments: BTreeMap<String, usize> = BTreeMap::new();

    let mut input_pins: Vec<Option<usize>> = vec![None; pla.nin];
    let mut output_pins: Vec<Option<usize>> = vec![None; pla.nout];

    // Step A1: Reserve dedicated clock pin when sequential.
    let mut clock_signal: Option<(String, usize)> = None;
    let detected_clk_name: Option<String> = if is_sequential {
        explicit_clk_norms
            .iter()
            .next()
            .cloned()
            .or_else(|| norm_map.keys().find(|k| is_clock_name(k)).cloned())
            .or_else(|| in_norms.iter().find(|k| is_clock_name(k)).cloned())
            .or_else(|| Some("clk".to_string()))
    } else {
        None
    };

    if let Some(clk_name) = detected_clk_name {
        let dedicated_clks = config.dedicated_clock_pins();
        let explicit_clk_pin = norm_map.get(&clk_name).copied().or_else(|| {
            norm_map
                .iter()
                .find(|(k, _)| is_clock_name(k))
                .map(|(_, &p)| p)
        });
        let clk_pin = if let Some(pin) = explicit_clk_pin {
            validate_pin_bounds_and_power(config, gal16v8_mode, &clk_name, pin)?;
            if !dedicated_clks.contains(&pin) {
                return Err(JedecError::InvalidClockPin {
                    signal: clk_name,
                    pin,
                    allowed: format_pin_list(dedicated_clks),
                });
            }
            locked_signals.insert(clk_name.clone());
            if norm_map.contains_key(&clk_name) {
                consumed_keys.insert(clk_name.clone());
            }
            for k in norm_map.keys() {
                if is_clock_name(k) {
                    consumed_keys.insert(k.clone());
                }
            }
            pin
        } else {
            // Collect pins explicitly locked to non-clock signals so multi-clock CPLDs
            // (CY37032) pick an unoccupied dedicated clock pin when the clock is implicit.
            let explicitly_taken: BTreeSet<usize> = norm_map
                .iter()
                .filter(|(k, _)| !is_clock_name(k) && *k != &clk_name)
                .map(|(_, &p)| p)
                .collect();
            dedicated_clks
                .iter()
                .copied()
                .find(|p| !explicitly_taken.contains(p))
                .unwrap_or(dedicated_clks[0])
        };

        occupied_pins.insert(clk_pin, clk_name.clone());
        pin_assignments.insert(clk_name.clone(), clk_pin);
        clock_signal = Some((clk_name, clk_pin));
    }

    // Step A2: Reserve dedicated /OE pin (Pin 11) in GAL16V8 Registered mode.
    let mut oe_signal: Option<(String, usize)> = None;
    if config.target == TargetDevice::Gal16V8 && gal16v8_mode == Gal16V8Mode::Registered {
        let explicit_oe = norm_map
            .iter()
            .find(|(k, _)| is_oe_name(k))
            .map(|(k, &p)| (k.clone(), p));
        let (oe_name, oe_pin) = if let Some((name, pin)) = explicit_oe {
            validate_pin_bounds_and_power(config, gal16v8_mode, &name, pin)?;
            if pin != 11 {
                return Err(JedecError::InvalidOePin {
                    signal: name,
                    pin,
                    expected: 11,
                });
            }
            locked_signals.insert(name.clone());
            consumed_keys.insert(name.clone());
            (name, pin)
        } else {
            ("/oe".to_string(), 11)
        };
        if let Some(prev) = occupied_pins.get(&oe_pin) {
            if prev != &oe_name {
                return Err(JedecError::DuplicatePinAssignment {
                    pin: oe_pin,
                    first: prev.clone(),
                    second: oe_name,
                });
            }
        }
        occupied_pins.insert(oe_pin, oe_name.clone());
        pin_assignments.insert(oe_name.clone(), oe_pin);
        oe_signal = Some((oe_name, oe_pin));
    }

    // Step A3 & B: Lock explicit outputs (and coupled registered feedback inputs).
    for out_idx in 0..pla.nout {
        let out_lbl = &out_labels[out_idx];
        let out_norm = &out_norms[out_idx];
        let base_norm = strip_reg_suffix(out_norm);

        let direct_pin = norm_map.get(out_norm).copied();
        let base_pin = base_norm.and_then(|b| norm_map.get(b).copied());

        let chosen_pin = match (base_pin, direct_pin) {
            (Some(bp), Some(dp)) if bp != dp => {
                return Err(JedecError::FeedbackPinMismatch {
                    signal: base_norm.unwrap_or(out_norm).to_string(),
                    input_pin: bp,
                    output_pin: dp,
                });
            }
            (Some(bp), _) => Some(bp),
            (None, Some(dp)) => Some(dp),
            (None, None) => None,
        };

        if let Some(pin) = chosen_pin {
            validate_pin_bounds_and_power(config, gal16v8_mode, out_lbl, pin)?;
            if config.pin_to_output_olmc(pin).is_none() {
                return Err(JedecError::InvalidPinForOutput {
                    signal: out_lbl.clone(),
                    pin,
                });
            }
            if let Some(prev) = occupied_pins.get(&pin) {
                return Err(JedecError::DuplicatePinAssignment {
                    pin,
                    first: prev.clone(),
                    second: out_lbl.clone(),
                });
            }
            occupied_pins.insert(pin, out_lbl.clone());
            output_pins[out_idx] = Some(pin);
            locked_signals.insert(out_norm.clone());
            consumed_keys.insert(out_norm.clone());
            pin_assignments.insert(out_lbl.clone(), pin);

            if let Some(b) = base_norm {
                if norm_map.contains_key(b) {
                    consumed_keys.insert(b.to_string());
                }
            }
            if let Some(in_idx) = out_fb_input[out_idx] {
                if config.pin_to_input_col_for_mode(pin, gal16v8_mode).is_none() {
                    return Err(JedecError::InvalidPinForInput {
                        signal: in_labels[in_idx].clone(),
                        pin,
                    });
                }
                input_pins[in_idx] = Some(pin);
                locked_signals.insert(in_norms[in_idx].clone());
                pin_assignments.insert(in_labels[in_idx].clone(), pin);
            }
        }
    }

    // Step A4 & B: Lock explicit inputs (skipping feedback inputs already bound to outputs).
    for in_idx in 0..pla.nin {
        if input_pins[in_idx].is_some() {
            continue;
        }
        let in_lbl = &in_labels[in_idx];
        let in_norm = &in_norms[in_idx];
        let Some(&pin) = norm_map.get(in_norm) else {
            continue;
        };

        validate_pin_bounds_and_power(config, gal16v8_mode, in_lbl, pin)?;
        if config.pin_to_input_col_for_mode(pin, gal16v8_mode).is_none() {
            return Err(JedecError::InvalidPinForInput {
                signal: in_lbl.clone(),
                pin,
            });
        }
        if let Some(prev) = occupied_pins.get(&pin) {
            let is_same_clock = clock_signal
                .as_ref()
                .map(|(clk_n, clk_p)| *clk_p == pin && clk_n == in_norm)
                .unwrap_or(false);
            if !is_same_clock {
                return Err(JedecError::DuplicatePinAssignment {
                    pin,
                    first: prev.clone(),
                    second: in_lbl.clone(),
                });
            }
        }
        occupied_pins.insert(pin, in_lbl.clone());
        input_pins[in_idx] = Some(pin);
        locked_signals.insert(in_norm.clone());
        consumed_keys.insert(in_norm.clone());
        pin_assignments.insert(in_lbl.clone(), pin);
    }

    // Step B (extra): Validate any remaining unconsumed explicit pin constraints so
    // illegal pins (out-of-range, VCC/GND/NC, collisions) are never silently ignored.
    for (key, &pin) in &norm_map {
        if consumed_keys.contains(key) {
            continue;
        }
        validate_pin_bounds_and_power(config, gal16v8_mode, key, pin)?;
        if let Some(prev) = occupied_pins.get(&pin) {
            if prev != key {
                return Err(JedecError::DuplicatePinAssignment {
                    pin,
                    first: prev.clone(),
                    second: key.clone(),
                });
            }
        }
    }

    // Step C1: Deterministic auto-assignment for unlocked outputs.
    let req_pts: Vec<usize> = (0..pla.nout)
        .map(|o| pla.on.iter().filter(|c| c.out_get(o)).count())
        .collect();
    let mut unlocked_outputs: Vec<usize> = (0..pla.nout)
        .filter(|&o| output_pins[o].is_none())
        .collect();
    if config.target == TargetDevice::Gal22V10 {
        // Best-fit largest functions first so 14-16 PT outputs land on center macrocells.
        unlocked_outputs.sort_by_key(|&o| (Reverse(req_pts[o]), o));
    }

    let default_out_pins = config.default_output_pins();
    for out_idx in unlocked_outputs {
        let out_lbl = &out_labels[out_idx];
        let needed = req_pts[out_idx];
        let candidate_pin = if config.target == TargetDevice::Gal22V10 {
            let free: Vec<usize> = default_out_pins
                .iter()
                .copied()
                .filter(|p| !occupied_pins.contains_key(p))
                .collect();
            free.iter()
                .copied()
                .filter(|&p| {
                    config
                        .pin_to_output_olmc(p)
                        .map(|olmc| config.terms_per_output[olmc] >= needed)
                        .unwrap_or(false)
                })
                .min_by_key(|&p| {
                    let olmc = config.pin_to_output_olmc(p).unwrap();
                    let pos = default_out_pins
                        .iter()
                        .position(|&dp| dp == p)
                        .unwrap_or(usize::MAX);
                    (config.terms_per_output[olmc], pos)
                })
                .or_else(|| {
                    free.into_iter().max_by_key(|&p| {
                        let olmc = config.pin_to_output_olmc(p).unwrap();
                        config.terms_per_output[olmc]
                    })
                })
        } else {
            default_out_pins
                .iter()
                .copied()
                .find(|p| !occupied_pins.contains_key(p))
        };

        let pin = candidate_pin.ok_or_else(|| JedecError::NoAvailablePin {
            signal: out_lbl.clone(),
            role: "output",
        })?;
        occupied_pins.insert(pin, out_lbl.clone());
        output_pins[out_idx] = Some(pin);
        pin_assignments.insert(out_lbl.clone(), pin);

        if let Some(in_idx) = out_fb_input[out_idx] {
            if config.pin_to_input_col_for_mode(pin, gal16v8_mode).is_none() {
                return Err(JedecError::InvalidPinForInput {
                    signal: in_labels[in_idx].clone(),
                    pin,
                });
            }
            input_pins[in_idx] = Some(pin);
            pin_assignments.insert(in_labels[in_idx].clone(), pin);
        }
    }

    // Step C2: Deterministic auto-assignment for unlocked inputs (dedicated pins first).
    let default_in_pins = config.default_input_pins(gal16v8_mode, is_sequential);
    for in_idx in 0..pla.nin {
        if input_pins[in_idx].is_some() {
            continue;
        }
        let in_lbl = &in_labels[in_idx];
        let in_norm = &in_norms[in_idx];

        // If this input IS the active sequential clock on GAL22V10/CY37032, reuse its clock pin.
        let pin = if let Some((ref clk_name, clk_pin)) = clock_signal {
            if clk_name == in_norm
                && config
                    .pin_to_input_col_for_mode(clk_pin, gal16v8_mode)
                    .is_some()
            {
                clk_pin
            } else {
                default_in_pins
                    .iter()
                    .copied()
                    .find(|p| !occupied_pins.contains_key(p))
                    .ok_or_else(|| JedecError::NoAvailablePin {
                        signal: in_lbl.clone(),
                        role: "input",
                    })?
            }
        } else {
            default_in_pins
                .iter()
                .copied()
                .find(|p| !occupied_pins.contains_key(p))
                .ok_or_else(|| JedecError::NoAvailablePin {
                    signal: in_lbl.clone(),
                    role: "input",
                })?
        };

        occupied_pins.insert(pin, in_lbl.clone());
        input_pins[in_idx] = Some(pin);
        pin_assignments.insert(in_lbl.clone(), pin);
    }

    // Resolve final physical arrays.
    let final_in_pins: Vec<usize> = input_pins.into_iter().map(|p| p.unwrap()).collect();
    let final_in_cols: Vec<usize> = final_in_pins
        .iter()
        .enumerate()
        .map(|(i, &pin)| {
            config
                .pin_to_input_col_for_mode(pin, gal16v8_mode)
                .ok_or_else(|| JedecError::InvalidPinForInput {
                    signal: in_labels[i].clone(),
                    pin,
                })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let final_out_pins: Vec<usize> = output_pins.into_iter().map(|p| p.unwrap()).collect();
    let final_out_olmcs: Vec<usize> = final_out_pins
        .iter()
        .enumerate()
        .map(|(o, &pin)| {
            config
                .pin_to_output_olmc(pin)
                .ok_or_else(|| JedecError::InvalidPinForOutput {
                    signal: out_labels[o].clone(),
                    pin,
                })
        })
        .collect::<Result<Vec<_>, _>>()?;

    Ok(PinPlacement {
        gal16v8_mode,
        is_sequential,
        clock_signal,
        oe_signal,
        input_pins: final_in_pins,
        input_cols: final_in_cols,
        input_is_reg_fb,
        output_pins: final_out_pins,
        output_olmcs: final_out_olmcs,
        output_is_registered,
        locked_signals,
        pin_assignments,
    })
}

/// Translate a parsed [`Pla`] into a [`JedecFile`] using the provided [`DeviceConfig`]
/// and optional physical `pin_mapping` (`signal_name -> 1-based physical pin`).
pub fn pla_to_jedec(
    pla: &Pla,
    config: &DeviceConfig,
    pin_mapping: Option<BTreeMap<String, usize>>,
) -> Result<JedecFile, JedecError> {
    pla_to_jedec_with_clocks(pla, config, pin_mapping.as_ref(), &[])
}

/// Same as [`pla_to_jedec`], passing explicit clock signal names detected by the `.prs` parser.
pub fn pla_to_jedec_with_clocks(
    pla: &Pla,
    config: &DeviceConfig,
    pin_mapping: Option<&BTreeMap<String, usize>>,
    explicit_clocks: &[String],
) -> Result<JedecFile, JedecError> {
    let placement = resolve_pin_placement(pla, config, pin_mapping, explicit_clocks)?;

    let mut jedec = JedecFile::new(
        format!("espresso-rs JEDEC output ({})", config.name),
        config.pins,
        config.total_fuses,
    );
    jedec.default_fuse = config.default_fuse;
    jedec.add_note(format!("DEVICE {}", config.name));
    jedec.add_note(format!("INPUTS {} OUTPUTS {}", pla.nin, pla.nout));

    if let Some(ilb) = &pla.input_labels {
        jedec.add_note(format!("ILB {}", ilb.join(" ")));
    }
    if let Some(ob) = &pla.output_labels {
        jedec.add_note(format!("OB {}", ob.join(" ")));
    }
    let pins_note = placement
        .pin_assignments
        .iter()
        .map(|(sig, pin)| format!("{sig}:{pin}"))
        .collect::<Vec<_>>()
        .join(" ");
    if !pins_note.is_empty() {
        jedec.add_note(format!("PINS {pins_note}"));
    }

    // Track which OLMCs are driven as outputs (vs. input-only / unused).
    let mut output_olmc_set = BTreeSet::new();
    for &olmc in &placement.output_olmcs {
        output_olmc_set.insert(olmc);
    }

    // GAL22V10 config bits (L5808..=L5827): default S0=0 (AL), S1=1 (COMB) so any I/O pin
    // used as an input or left unused reads the external pin instead of internal /Q.
    let mut gal22_config_bits = vec![false; config.max_outputs * 2];
    if config.target == TargetDevice::Gal22V10 {
        for olmc in 0..config.max_outputs {
            gal22_config_bits[olmc * 2 + 1] = true; // S1 = 1 (COMB)
        }
    }

    // GAL16V8 config bits (L2048..=L2193, 146 bits):
    // - 0..8   (L2048..=2055): XOR (1 = AH)
    // - 8..72  (L2056..=2119): UES
    // - 72..80 (L2120..=2127): AC1 (Simple: 0=OUT,1=INP; Registered: 0=D-FF,1=COMB)
    // - 80..144(L2128..=2191): PTD (1 = PT enabled)
    // - 144    (L2192):        SYN (CG0)
    // - 145    (L2193):        AC0 (CG1)
    let mut gal16_config_bits = if config.target == TargetDevice::Gal16V8 {
        let mut cfg = vec![false; 146];
        match placement.gal16v8_mode {
            Gal16V8Mode::Simple => {
                // SYN = 1, AC0 = 0
                cfg[144] = true;
                cfg[145] = false;
                // Mark I/O pins used strictly as inputs with AC1 = 1 (except pins 15, 16)
                for &in_pin in &placement.input_pins {
                    if let Some(olmc) = config.pin_to_output_olmc(in_pin) {
                        if !output_olmc_set.contains(&olmc) {
                            cfg[72 + olmc] = true;
                        }
                    }
                }
            }
            Gal16V8Mode::Complex => {
                cfg[144] = true;
                cfg[145] = true;
                cfg[72..80].fill(true);
            }
            Gal16V8Mode::Registered => {
                // SYN = 0, AC0 = 1
                cfg[144] = false;
                cfg[145] = true;
                // Default all OLMCs to combinational/input (AC1 = 1); registered outputs set AC1 = 0 below.
                cfg[72..80].fill(true);
            }
        }
        cfg
    } else {
        Vec::new()
    };

    for (out_idx, &olmc_idx) in placement.output_olmcs.iter().enumerate() {
        let is_reg = placement.output_is_registered[out_idx];
        let cubes: Vec<_> = pla.on.iter().filter(|c| c.out_get(out_idx)).collect();

        let available_pts = match config.target {
            TargetDevice::Gal16V8 => match placement.gal16v8_mode {
                Gal16V8Mode::Simple => 8,
                Gal16V8Mode::Complex => 7,
                Gal16V8Mode::Registered => {
                    if is_reg {
                        8
                    } else {
                        7
                    }
                }
            },
            _ => config.terms_per_output[olmc_idx],
        };

        if cubes.len() > available_pts {
            return Err(JedecError::TooManyProductTerms {
                output: out_idx,
                required: cubes.len(),
                available: available_pts,
            });
        }

        let base_addr = config.output_base_fuse[olmc_idx];

        match config.target {
            TargetDevice::Gal22V10 => {
                // Always enable OE row (all 1s) so constant '0' outputs actively drive LOW.
                jedec.add_block(base_addr, vec![true; config.cols_per_term])?;
                // S0 = 1 (Active-High), S1 = 0 (D-FF Registered) or 1 (Combinational).
                gal22_config_bits[olmc_idx * 2] = true;
                gal22_config_bits[olmc_idx * 2 + 1] = !is_reg;

                for (pt_idx, cube) in cubes.iter().enumerate() {
                    let row = encode_spld_and_row(
                        cube.input(),
                        &placement.input_cols,
                        &placement.input_is_reg_fb,
                        config.cols_per_term,
                    );
                    let pt_addr = base_addr + (1 + pt_idx) * config.cols_per_term;
                    jedec.add_block(pt_addr, row)?;
                }
            }
            TargetDevice::Gal16V8 => {
                // XOR bit: 1 = Active-High
                gal16_config_bits[olmc_idx] = true;

                let pt_row_offset = match placement.gal16v8_mode {
                    Gal16V8Mode::Simple => {
                        gal16_config_bits[72 + olmc_idx] = false;
                        0
                    }
                    Gal16V8Mode::Complex => {
                        gal16_config_bits[72 + olmc_idx] = true;
                        jedec.add_block(base_addr, vec![true; config.cols_per_term])?;
                        gal16_config_bits[80 + olmc_idx * 8] = true;
                        1
                    }
                    Gal16V8Mode::Registered => {
                        if is_reg {
                            gal16_config_bits[72 + olmc_idx] = false; // D-FF registered (8 PTs)
                            0
                        } else {
                            gal16_config_bits[72 + olmc_idx] = true; // Combinational (PT0 = OE + 7 PTs)
                            jedec.add_block(base_addr, vec![true; config.cols_per_term])?;
                            gal16_config_bits[80 + olmc_idx * 8] = true;
                            1
                        }
                    }
                };

                for (pt_idx, cube) in cubes.iter().enumerate() {
                    let row = encode_spld_and_row(
                        cube.input(),
                        &placement.input_cols,
                        &placement.input_is_reg_fb,
                        config.cols_per_term,
                    );
                    let pt_slot = pt_row_offset + pt_idx;
                    let pt_addr = base_addr + pt_slot * config.cols_per_term;
                    jedec.add_block(pt_addr, row)?;
                    // Enable PTD bit at L2128..=L2191 (offset 80 from L2048).
                    gal16_config_bits[80 + olmc_idx * 8 + pt_slot] = true;
                }
            }
            TargetDevice::Cy37032 => {
                // Handled in dense 15,034-fuse builder below.
                let _ = base_addr;
            }
        }
    }

    match config.target {
        TargetDevice::Cy37032 => {
            build_cy37032_dense_fuses(pla, config, &placement, &mut jedec)?;
        }
        TargetDevice::Gal22V10 if pla.nout > 0 => {
            jedec.add_block(config.config_base_fuse, gal22_config_bits)?;
        }
        TargetDevice::Gal16V8 => {
            jedec.add_block(config.config_base_fuse, gal16_config_bits)?;
        }
        TargetDevice::Gal22V10 => {}
    }

    Ok(jedec)
}

/// Encode a single PLA input cube directly across global SPLD AND-array columns
/// (`true_col = phys_col * 2`, `comp_col = true_col + 1`).
///
/// On GAL16V8/GAL22V10, registered macrocells feed back `/Q` (`QBAR_REG_FB`), so
/// literals referencing a registered feedback input swap `One` and `Zero`.
fn encode_spld_and_row(
    inp: &crate::cube::Cube,
    input_cols: &[usize],
    input_is_reg_fb: &[bool],
    cols_per_term: usize,
) -> Vec<bool> {
    let mut row = vec![true; cols_per_term];
    for (in_idx, &phys_col) in input_cols.iter().enumerate() {
        let true_col = phys_col * 2;
        let comp_col = true_col + 1;
        let inverted = input_is_reg_fb.get(in_idx).copied().unwrap_or(false);
        match inp.get(in_idx) {
            Part::One => {
                if inverted {
                    row[true_col] = true;
                    row[comp_col] = false;
                } else {
                    row[true_col] = false;
                    row[comp_col] = true;
                }
            }
            Part::Zero => {
                if inverted {
                    row[true_col] = false;
                    row[comp_col] = true;
                } else {
                    row[true_col] = true;
                    row[comp_col] = false;
                }
            }
            Part::DontCare | Part::Empty => {
                row[true_col] = true;
                row[comp_col] = true;
            }
        }
    }
    row
}

/// Deterministic augmenting-path bipartite matching from CY37032 input columns to the
/// 39 LAB PIM channels (`0..39`), guaranteeing zero channel collisions within each LAB.
fn route_cy37032_pim(
    lab: usize,
    used_inputs: &[(usize, usize)], // (phys_col, phys_pin)
) -> Result<BTreeMap<usize, (usize, usize)>, JedecError> {
    const NUM_CHANNELS: usize = 39;
    let mut owner: [Option<usize>; NUM_CHANNELS] = [None; NUM_CHANNELS]; // channel -> index into used_inputs

    fn try_assign(
        item: usize,
        used_inputs: &[(usize, usize)],
        owner: &mut [Option<usize>; NUM_CHANNELS],
        visited: &mut [bool; NUM_CHANNELS],
    ) -> bool {
        let col = used_inputs[item].0;
        let Some((_, candidates)) = DeviceConfig::cy37032_pim_candidates(col) else {
            return false;
        };
        for &ch in candidates {
            if visited[ch] {
                continue;
            }
            visited[ch] = true;
            if owner[ch].is_none() || try_assign(owner[ch].unwrap(), used_inputs, owner, visited) {
                owner[ch] = Some(item);
                return true;
            }
        }
        false
    }

    for (idx, &(_, pin)) in used_inputs.iter().enumerate() {
        let mut visited = [false; NUM_CHANNELS];
        if !try_assign(idx, used_inputs, &mut owner, &mut visited) {
            return Err(JedecError::PimRoutingConflict { lab, pin });
        }
    }

    let mut result = BTreeMap::new();
    for (ch, slot) in owner.iter().enumerate() {
        if let Some(item_idx) = slot {
            let col = used_inputs[*item_idx].0;
            let (mux_bit, _) = DeviceConfig::cy37032_pim_candidates(col).unwrap();
            result.insert(col, (ch, mux_bit));
        }
    }
    Ok(result)
}

/// Build the full 15,034-fuse dense CY37032VP44 image matching `c32p44.phy` defaults:
/// - 2 LABs × 7,501 fuses (`0..7501`, `7501..15002`)
/// - Global dedicated input / static fuses (`15002..15034`)
fn build_cy37032_dense_fuses(
    pla: &Pla,
    config: &DeviceConfig,
    placement: &PinPlacement,
    jedec: &mut JedecFile,
) -> Result<(), JedecError> {
    const LAB_STRIDE: usize = 7501;
    const COLS: usize = 78;
    const PTM_PTS: usize = 80;
    const MC_PT_START: [usize; 16] = [0, 6, 10, 14, 18, 22, 26, 30, 34, 38, 42, 46, 50, 54, 58, 64];

    let mut fuses = vec![true; config.total_fuses];

    // Initialize both LABs with Cypress c32p44.phy defaults
    for lab in 0..2 {
        let lb = lab * LAB_STRIDE;
        // 6786..6978: PTM Steering Array (16 macrocells × 12 bits = 192 zeros)
        fuses[lb + 6786..lb + 6978].fill(false);

        // 6978..7090: Macrocells Config Bits (16 × 7 bits: "1111001" = CLK2=37, COMB, AL, PIN, APAR=GND)
        for mc in 0..16 {
            let off = lb + 6978 + mc * 7;
            fuses[off..off + 7].copy_from_slice(&[true, true, true, true, false, false, true]);
        }

        // 7090..7138: OE Muxes (16 × 3 bits = 48 zeros)
        fuses[lb + 7090..lb + 7138].fill(false);

        // 7138..7149: Bank Polarity Config (11 zeros)
        fuses[lb + 7138..lb + 7149].fill(false);

        // 7149..7500: PIM Interconnect Array (39 × 9 bits: "111111110")
        for pim in 0..39 {
            let off = lb + 7149 + pim * 9;
            fuses[off..off + 9]
                .copy_from_slice(&[true, true, true, true, true, true, true, true, false]);
        }

        // 7500: LAB Power (0 = HIGHPWRLAB)
        fuses[lb + 7500] = false;
    }

    // 15002..15022: Dedicated inputs 33..37 (5 × 4 bits: "1100")
    for inp in 0..5 {
        let off = 15002 + inp * 4;
        fuses[off..off + 4].copy_from_slice(&[true, true, false, false]);
    }
    // 15022..15026: CIPOL (4 zeros), 15026: BUS_HOLD (0), 15027..15034: STATIC FUSES (7 zeros)
    fuses[15022..15034].fill(false);

    let clk_bits = placement
        .clock_signal
        .as_ref()
        .and_then(|(_, pin)| DeviceConfig::cy37032_clk2_bits(*pin))
        .unwrap_or((true, true));

    // Pre-route PIM inputs deterministically per active LAB so no two inputs collide.
    let mut lab_pim_maps: [BTreeMap<usize, (usize, usize)>; 2] = [BTreeMap::new(), BTreeMap::new()];
    let mut lab_used_inputs: [BTreeMap<usize, usize>; 2] = [BTreeMap::new(), BTreeMap::new()];
    for (out_idx, &olmc_idx) in placement.output_olmcs.iter().enumerate() {
        let lab = olmc_idx / 16;
        for cube in pla.on.iter().filter(|c| c.out_get(out_idx)) {
            let inp = cube.input();
            for (in_idx, &phys_col) in placement.input_cols.iter().enumerate() {
                if matches!(inp.get(in_idx), Part::One | Part::Zero) {
                    lab_used_inputs[lab].insert(phys_col, placement.input_pins[in_idx]);
                }
            }
        }
    }
    for lab in 0..2 {
        if !lab_used_inputs[lab].is_empty() {
            let inputs_vec: Vec<(usize, usize)> = lab_used_inputs[lab]
                .iter()
                .map(|(&col, &pin)| (col, pin))
                .collect();
            lab_pim_maps[lab] = route_cy37032_pim(lab + 1, &inputs_vec)?;
            let lb = lab * LAB_STRIDE;
            for &(pim_col, mux_bit) in lab_pim_maps[lab].values() {
                let pim_off = lb + 7149 + pim_col * 9;
                fuses[pim_off..pim_off + 9].fill(true);
                fuses[pim_off + mux_bit] = false;
            }
        }
    }

    // Track allocated PTM product-term rows per LAB to prevent overlap across adjacent macrocells.
    let mut used_pt_rows = [[false; PTM_PTS]; 2];

    for (out_idx, &olmc_idx) in placement.output_olmcs.iter().enumerate() {
        let lab = olmc_idx / 16;
        let local_mc = olmc_idx % 16;
        let lb = lab * LAB_STRIDE;
        let is_reg = placement.output_is_registered[out_idx];

        // Configure macrocell polarity (AH) and OE2 (VCC) even for constant '0' outputs.
        let cfg_off = lb + 6978 + local_mc * 7;
        fuses[cfg_off + 4] = true; // POL = AH
        if is_reg {
            fuses[cfg_off] = clk_bits.0; // CLK2[0]
            fuses[cfg_off + 1] = clk_bits.1; // CLK2[1]
            fuses[cfg_off + 2] = false; // REG2 = D (00)
            fuses[cfg_off + 3] = false;
            fuses[cfg_off + 5] = false; // CLK_PT = PIN
        }
        // OE2 = VCC ("100")
        fuses[lb + 7090 + local_mc * 3] = true;

        let cubes: Vec<_> = pla.on.iter().filter(|c| c.out_get(out_idx)).collect();
        if cubes.len() > 5 {
            return Err(JedecError::TooManyProductTerms {
                output: out_idx,
                required: cubes.len(),
                available: 5,
            });
        }

        let start = MC_PT_START[local_mc];
        let mut candidate_rows = Vec::with_capacity(16);
        for off in 2..16 {
            if start + off < PTM_PTS {
                candidate_rows.push(start + off);
            }
        }
        for off in 0..2 {
            if start + off < PTM_PTS {
                candidate_rows.push(start + off);
            }
        }

        for (pt_idx, cube) in cubes.iter().enumerate() {
            let Some(pt_row) = candidate_rows
                .iter()
                .copied()
                .find(|&r| !used_pt_rows[lab][r])
            else {
                return Err(JedecError::TooManyProductTerms {
                    output: out_idx,
                    required: cubes.len(),
                    available: pt_idx,
                });
            };
            used_pt_rows[lab][pt_row] = true;

            let row_off = lb + pt_row * COLS;
            let inp = cube.input();
            for (in_idx, &phys_col) in placement.input_cols.iter().enumerate() {
                match inp.get(in_idx) {
                    Part::One | Part::Zero => {
                        let &(pim_col, _) = lab_pim_maps[lab].get(&phys_col).unwrap();
                        let true_col = pim_col * 2;
                        let comp_col = true_col + 1;
                        if inp.get(in_idx) == Part::One {
                            fuses[row_off + true_col] = false;
                            fuses[row_off + comp_col] = true;
                        } else {
                            fuses[row_off + true_col] = true;
                            fuses[row_off + comp_col] = false;
                        }
                    }
                    Part::DontCare | Part::Empty => {}
                }
            }
            // Program PTM steering bit for this macrocell (row start+2 -> bit 1, matching test.jed).
            let rel = pt_row - start;
            let steer_bit = if (1..=12).contains(&rel) {
                rel - 1
            } else {
                pt_idx.min(11)
            };
            fuses[lb + 6786 + local_mc * 12 + steer_bit] = true;
        }
    }

    jedec.add_block(0, fuses)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transmission_checksum_sums_all_ascii_bytes_from_stx_to_etx() {
        let pla = Pla::parse(
            "\
.i 2
.o 1
.ilb a b
.ob y
.p 1
11 1
.e
",
        )
        .unwrap();

        let cfg = DeviceConfig::gal22v10();
        let jedec = pla_to_jedec(&pla, &cfg, None).unwrap();
        let text = jedec.to_jedec_string();

        assert!(text.starts_with(STX), "JEDEC must start with STX (0x02)");
        assert!(text.contains("*QP24*"));
        assert!(text.contains("*QF5828*"));
        assert!(text.contains("*F0*"));
        assert!(text.contains("*L0044 "));
        // Auto-assign places a -> Pin 2 (col 2, bits 4..5), b -> Pin 3 (col 4, bits 8..9), y -> Pin 23 (OLMC 0)
        assert!(text.contains("*L0088 1111011101"));

        let etx_pos = text.find(ETX).expect("JEDEC must contain ETX (0x03)");
        let expected_sum: u16 = text.as_bytes()[..=etx_pos]
            .iter()
            .fold(0u16, |acc, &b| acc.wrapping_add(b as u16));

        let suffix = text[etx_pos + 1..].trim();
        assert_eq!(
            suffix,
            format!("{expected_sum:04X}"),
            "transmission checksum after ETX must equal 16-bit ASCII sum of STX..=ETX"
        );
    }

    #[test]
    fn rejects_pla_exceeding_device_limits() {
        let cfg = DeviceConfig::gal22v10();
        let too_many_in = Pla::parse(".i 23\n.o 1\n.e\n").unwrap();
        assert!(matches!(
            pla_to_jedec(&too_many_in, &cfg, None),
            Err(JedecError::TooManyInputs { .. })
        ));

        let too_many_out = Pla::parse(".i 2\n.o 11\n.e\n").unwrap();
        assert!(matches!(
            pla_to_jedec(&too_many_out, &cfg, None),
            Err(JedecError::TooManyOutputs { .. })
        ));
    }

    #[test]
    fn manual_pin_mapping_places_fuses_at_exact_interleaved_gal22v10_addresses() {
        let pla = Pla::parse(
            "\
.i 2
.o 1
.ilb en d
.ob y
.p 1
10 1
.e
",
        )
        .unwrap();

        let cfg = DeviceConfig::gal22v10();
        // Interleaved C22V10 columns (`pld.drc`):
        // en -> Pin 4 (col 6 -> bits 12..14 = 01),
        // d  -> Pin 5 (col 8 -> bits 16..18 = 10),
        // y  -> Pin 22 (OLMC 1 -> OE at L0440, PT0 at L0484)
        let pin_map = parse_pin_map_json(r#"{"en": 4, "d": 5, "y": 22}"#).unwrap();
        let jedec = pla_to_jedec(&pla, &cfg, pin_map).unwrap();
        let text = jedec.to_jedec_string();

        // OE row for OLMC 1 (Pin 22) starts at 44 + 9 * 44 = 440
        assert!(text.contains("*L0440 11111111111111111111111111111111111111111111*"));
        // PT0 row for OLMC 1 starts at 484:
        // bits 0..12 = 1s, bits 12..14 (col 6, en=1) = 01, bits 14..16 = 11, bits 16..18 (col 8, d=0) = 10
        assert!(text.contains("*L0484 11111111111101111011111111111111111111111111*"));
        // Config bits at 5808: all unused OLMCs have S1=1 (01), OLMC 1 is COMB active-high (11)
        assert!(text.contains("*L5808 01110101010101010101*"));
    }

    #[test]
    fn cy37032_generates_valid_15034_fuse_jedec_with_f1_default_and_checksum() {
        let pla = Pla::parse(
            "\
.i 2
.o 1
.ilb a b
.ob y
.p 1
11 1
.e
",
        )
        .unwrap();

        let cfg = TargetDevice::Cy37032.config();
        let pin_map = parse_pin_map_json(r#"{"a": 10, "b": 13, "y": 24}"#).unwrap();
        let jedec = pla_to_jedec(&pla, &cfg, pin_map).unwrap();
        let text = jedec.to_jedec_string();

        assert!(text.contains("*QP37*"));
        assert!(text.contains("*QF15034*"));
        assert!(text.contains("*F1*"));
        assert!(text.contains("*L00000 "));

        let etx_pos = text.find(ETX).unwrap();
        let expected_sum: u16 = text.as_bytes()[..=etx_pos]
            .iter()
            .fold(0u16, |acc, &b| acc.wrapping_add(b as u16));
        assert_eq!(text[etx_pos + 1..].trim(), format!("{expected_sum:04X}"));
    }

    #[test]
    fn cy37032_fuse_checksum_matches_cypress_cfd21_on_test_jed_image() {
        let pla = Pla::parse(".i 2\n.o 1\n.ilb a b\n.ob y\n.p 1\n11 1\n.e\n").unwrap();
        let cfg = TargetDevice::Cy37032.config();
        // Exact c37kfit.exe pinout from warp_test/test.jed: a->Pin 13 (L34), b->Pin 10 (L33), y->Pin 2 (L1)
        let pin_map = parse_pin_map_json(r#"{"a": 13, "b": 10, "y": 2}"#).unwrap();
        let jedec = pla_to_jedec(&pla, &cfg, pin_map).unwrap();

        assert_eq!(jedec.blocks.len(), 1);
        assert_eq!(jedec.blocks[0].bits.len(), 15034);
        assert_eq!(
            jedec.fuse_checksum(),
            0xFD21,
            "16-bit fuse checksum must match Cypress c37kfit.exe CFD21* bit-for-bit"
        );
    }

    #[test]
    fn gal16v8_generates_valid_2194_fuse_jedec_with_checksum() {
        let pla = Pla::parse(
            "\
.i 2
.o 1
.ilb a b
.ob y
.p 1
11 1
.e
",
        )
        .unwrap();

        let cfg = TargetDevice::Gal16V8.config();
        assert_eq!(cfg.total_fuses, 2194);
        assert_eq!(cfg.pins, 20);

        // Interleaved C16V8B (`pld.drc`): a -> Pin 2 (col 0, bits 0..2), b -> Pin 3 (col 2, bits 4..6), y -> Pin 19 (OLMC 0)
        let pin_map = parse_pin_map_json(r#"{"a": 2, "b": 3, "y": 19}"#).unwrap();
        let jedec = pla_to_jedec(&pla, &cfg, pin_map).unwrap();
        let text = jedec.to_jedec_string();

        assert!(text.contains("*QP20*"));
        assert!(text.contains("*QF2194*"));
        assert!(text.contains("*F0*"));
        assert!(text.contains("*L0000 01110111111111111111111111111111*"));
        // Reject assigning an output to dedicated input pins 2..=9
        let bad_out = parse_pin_map_json(r#"{"a": 2, "b": 3, "y": 4}"#).unwrap();
        assert!(pla_to_jedec(&pla, &cfg, bad_out).is_err());

        let expected_fuse_csum = format!("*C{:04X}*", jedec.fuse_checksum());
        assert!(text.contains(&expected_fuse_csum));

        let etx_pos = text.find(ETX).unwrap();
        let expected_tx = JedecFile::transmission_checksum(&text[..=etx_pos]);
        assert_eq!(text[etx_pos + 1..].trim(), format!("{expected_tx:04X}"));
    }

    fn fuse_bit(jedec: &JedecFile, addr: usize) -> bool {
        let mut val = jedec.default_fuse;
        for b in &jedec.blocks {
            if addr >= b.address && addr < b.address + b.bits.len() {
                val = b.bits[addr - b.address];
            }
        }
        val
    }

    #[test]
    fn gal16v8_simple_extreme_center_and_io_input() {
        let pla = Pla::parse(
            "\
.i 4
.o 2
.ilb a b c d
.ob y0 y1
.p 3
10-- 10
--1- 01
---1 01
.e
",
        )
        .unwrap();
        let cfg = TargetDevice::Gal16V8.config();
        let pin_map =
            parse_pin_map_json(r#"{"a":2,"b":9,"c":1,"d":11,"y0":19,"y1":12}"#).unwrap();
        let jedec = pla_to_jedec(&pla, &cfg, pin_map).unwrap();
        // Simple mode: SYN (L2192) = 1, AC0 (L2193) = 0
        assert!(fuse_bit(&jedec, 2192));
        assert!(!fuse_bit(&jedec, 2193));
        // AC1 (L2120..2127): OLMC0 (Pin 19) = 0, OLMC7 (Pin 12) = 0
        assert!(!fuse_bit(&jedec, 2120));
        assert!(!fuse_bit(&jedec, 2127));
        // PTD (L2128..2191): OLMC0 PT0 = 1, OLMC7 PT0 & PT1 = 1
        assert!(fuse_bit(&jedec, 2128));
        assert!(fuse_bit(&jedec, 2128 + 7 * 8));
        assert!(fuse_bit(&jedec, 2128 + 7 * 8 + 1));

        // Center OLMCs 16 (OLMC3) and 15 (OLMC4)
        let center_map =
            parse_pin_map_json(r#"{"a":2,"b":9,"c":1,"d":11,"y0":16,"y1":15}"#).unwrap();
        assert!(pla_to_jedec(&pla, &cfg, center_map).is_ok());

        // I/O pin 14 used as input in Simple mode -> AC1[5] (L2125) = 1
        let io_in_pla = Pla::parse(".i 2\n.o 1\n.ilb a x_in\n.ob y\n.p 1\n11 1\n.e\n").unwrap();
        let io_in_map = parse_pin_map_json(r#"{"a":2,"x_in":14,"y":15}"#).unwrap();
        let io_jed = pla_to_jedec(&io_in_pla, &cfg, io_in_map).unwrap();
        assert!(fuse_bit(&io_jed, 2125), "Pin 14 input must set AC1[5]=1");
        assert!(!fuse_bit(&io_jed, 2124), "Pin 15 output must set AC1[4]=0");
        // Verify x_in column 9 (bits 18..20 = 01)
        assert!(!fuse_bit(&io_jed, 4 * 256 + 18));
        assert!(fuse_bit(&io_jed, 4 * 256 + 19));
    }

    #[test]
    fn gal16v8_registered_counter_and_mixed_7pt_limit() {
        let cnt_bytes = include_bytes!("../warp_test/counter.prs");
        let pla_text = crate::prs_bytes_to_pla(cnt_bytes).unwrap();
        let min_pla = crate::minimize_pla(&pla_text).unwrap();
        let pla = Pla::parse(&min_pla).unwrap();
        let cfg = TargetDevice::Gal16V8.config();
        let pin_map = parse_pin_map_json(
            r#"{"clk":1,"oe":11,"en":2,"count[3]":19,"count[2]":16,"count[1]":15,"count[0]":12}"#,
        )
        .unwrap();
        let jedec = pla_to_jedec_with_clocks(
            &pla,
            &cfg,
            pin_map.as_ref(),
            &["clk".to_string()],
        )
        .unwrap();
        // Registered mode: SYN (L2192) = 0, AC0 (L2193) = 1
        assert!(!fuse_bit(&jedec, 2192));
        assert!(fuse_bit(&jedec, 2193));
        // AC1 = 0 (Registered) for OLMCs 0 (19), 3 (16), 4 (15), 7 (12)
        for olmc in [0, 3, 4, 7] {
            assert!(!fuse_bit(&jedec, 2120 + olmc));
        }

        // Verify QBAR_REG_FB inversion: count[0].d = !en & count[0] | en & !count[0]
        let reg_pla = Pla::parse(
            "\
.i 2
.o 1
.ilb en q
.ob q.d
.p 1
11 1
.e
",
        )
        .unwrap();
        let reg_map = parse_pin_map_json(r#"{"clk":1,"en":2,"q":19}"#).unwrap();
        let reg_jed = pla_to_jedec(&reg_pla, &cfg, reg_map).unwrap();
        // q = Pin 19 in Registered mode -> col 1 (bits 2..4); inverted QBAR_REG_FB -> One encoded as (1, 0)
        assert!(fuse_bit(&reg_jed, 2));
        assert!(!fuse_bit(&reg_jed, 3));

        // Mixed Registered + Combinational: 7 PTs OK, 8 PTs rejected
        let mut ok_src = String::from(".i 4\n.o 2\n.ilb a b c d\n.ob q.d y\n");
        let pts = [
            "0000", "0011", "0101", "0110", "1001", "1010", "1100", "1111",
        ];
        for p in &pts[..7] {
            ok_src.push_str(&format!("{p} 01\n"));
        }
        ok_src.push_str("1000 10\n.e\n");
        let ok_pla = Pla::parse(&ok_src).unwrap();
        let ok_map = parse_pin_map_json(r#"{"clk":1,"q.d":19,"y":12}"#).unwrap();
        let ok_jed = pla_to_jedec(&ok_pla, &cfg, ok_map).unwrap();
        assert!(!fuse_bit(&ok_jed, 2120)); // q.d registered
        assert!(fuse_bit(&ok_jed, 2127)); // y combinational (AC1=1, PT0=OE)

        let mut bad_src = String::from(".i 4\n.o 2\n.ilb a b c d\n.ob q.d y\n");
        for p in &pts {
            bad_src.push_str(&format!("{p} 01\n"));
        }
        bad_src.push_str("1000 10\n.e\n");
        let bad_pla = Pla::parse(&bad_src).unwrap();
        let bad_map = parse_pin_map_json(r#"{"clk":1,"q.d":19,"y":12}"#).unwrap();
        assert!(matches!(
            pla_to_jedec(&bad_pla, &cfg, bad_map),
            Err(JedecError::TooManyProductTerms {
                output: 1,
                required: 8,
                available: 7
            })
        ));
    }

    #[test]
    fn gal16v8_rejects_all_invalid_constraints() {
        let cfg = TargetDevice::Gal16V8.config();
        let comb = Pla::parse(".i 2\n.o 1\n.ilb a b\n.ob y\n.p 1\n11 1\n.e\n").unwrap();
        for bad_y in [0usize, 1, 2, 9, 10, 11, 20, 21] {
            let m = parse_pin_map_json(&format!(r#"{{"a":2,"b":3,"y":{bad_y}}}"#)).unwrap();
            assert!(
                pla_to_jedec(&comb, &cfg, m).is_err(),
                "expected output pin {bad_y} to be rejected on GAL16V8"
            );
        }
        for bad_in in [0usize, 10, 15, 16, 20, 21] {
            let m = parse_pin_map_json(&format!(r#"{{"a":{bad_in},"b":3,"y":19}}"#)).unwrap();
            assert!(
                pla_to_jedec(&comb, &cfg, m).is_err(),
                "expected input pin {bad_in} to be rejected on GAL16V8 Simple"
            );
        }
        // Cross-direction collision on Pin 19
        let cross = parse_pin_map_json(r#"{"a":19,"b":3,"y":19}"#).unwrap();
        assert!(matches!(
            pla_to_jedec(&comb, &cfg, cross),
            Err(JedecError::DuplicatePinAssignment { pin: 19, .. })
        ));

        let seq = Pla::parse(".i 2\n.o 1\n.ilb en q\n.ob q.d\n.p 1\n11 1\n.e\n").unwrap();
        assert!(matches!(
            pla_to_jedec(
                &seq,
                &cfg,
                parse_pin_map_json(r#"{"clk":2,"en":3,"q":19}"#).unwrap()
            ),
            Err(JedecError::InvalidClockPin { pin: 2, .. })
        ));
        assert!(matches!(
            pla_to_jedec(
                &seq,
                &cfg,
                parse_pin_map_json(r#"{"clk":1,"oe":9,"en":2,"q":19}"#).unwrap()
            ),
            Err(JedecError::InvalidOePin {
                pin: 9,
                expected: 11,
                ..
            })
        ));
        assert!(matches!(
            pla_to_jedec(
                &seq,
                &cfg,
                parse_pin_map_json(r#"{"clk":1,"en":2,"q":18,"q.d":19}"#).unwrap()
            ),
            Err(JedecError::FeedbackPinMismatch {
                input_pin: 18,
                output_pin: 19,
                ..
            })
        ));
        // Input attempting to occupy dedicated CLK (Pin 1) or /OE (Pin 11) in Registered mode
        assert!(pla_to_jedec(
            &seq,
            &cfg,
            parse_pin_map_json(r#"{"en":1,"q":19}"#).unwrap()
        )
        .is_err());
        assert!(pla_to_jedec(
            &seq,
            &cfg,
            parse_pin_map_json(r#"{"en":11,"q":19}"#).unwrap()
        )
        .is_err());
    }

    #[test]
    fn gal22v10_interleaved_extremes_pt_capacity_and_constant_zero() {
        let cfg = TargetDevice::Gal22V10.config();
        let pla = Pla::parse(
            "\
.i 4
.o 3
.ilb a b c d
.ob y0 y1 y2
.p 3
1--- 100
-1-- 010
--11 001
.e
",
        )
        .unwrap();
        let map =
            parse_pin_map_json(r#"{"a":1,"b":2,"c":11,"d":13,"y0":23,"y1":19,"y2":14}"#).unwrap();
        let jed = pla_to_jedec(&pla, &cfg, map).unwrap();
        // a (Pin 1) = col 0 (bits 0..2), b (Pin 2) = col 2 (bits 4..6),
        // c (Pin 11) = col 20 (bits 40..42), d (Pin 13) = col 21 (bits 42..44)
        assert!(!fuse_bit(&jed, 88));
        assert!(fuse_bit(&jed, 89));
        assert!(!fuse_bit(&jed, 2200 + 4));
        assert!(fuse_bit(&jed, 2200 + 5));
        assert!(!fuse_bit(&jed, 5412 + 40));
        assert!(fuse_bit(&jed, 5412 + 41));
        assert!(!fuse_bit(&jed, 5412 + 42));
        assert!(fuse_bit(&jed, 5412 + 43));

        // 16-PT function (5-var XOR): fits center Pin 19/18 & auto best-fit; fails Pin 23/14/20
        let mut xor5 = String::from(".i 5\n.o 2\n.ilb x0 x1 x2 x3 x4\n.ob f16 f2\n");
        for m in 0u8..32 {
            if m.count_ones() % 2 == 1 {
                xor5.push_str(&format!("{m:05b} 10\n"));
            }
        }
        xor5.push_str("10000 01\n01000 01\n.e\n");
        let xor_pla = Pla::parse(&xor5).unwrap();
        let auto_placement = resolve_pin_placement(&xor_pla, &cfg, None, &[]).unwrap();
        assert!(
            matches!(auto_placement.pin_assignments["f16"], 18 | 19),
            "best-fit must place 16-PT f16 on Pin 18 or 19, got {}",
            auto_placement.pin_assignments["f16"]
        );
        assert!(pla_to_jedec(&xor_pla, &cfg, parse_pin_map_json(r#"{"f16":19,"f2":23}"#).unwrap()).is_ok());
        assert!(matches!(
            pla_to_jedec(&xor_pla, &cfg, parse_pin_map_json(r#"{"f16":23,"f2":19}"#).unwrap()),
            Err(JedecError::TooManyProductTerms {
                required: 16,
                available: 8,
                ..
            })
        ));
        assert!(matches!(
            pla_to_jedec(&xor_pla, &cfg, parse_pin_map_json(r#"{"f16":20,"f2":19}"#).unwrap()),
            Err(JedecError::TooManyProductTerms {
                required: 16,
                available: 14,
                ..
            })
        ));

        // I/O pin as input (Pin 23 -> S1=1, OE=0) and constant '0' output (Pin 22 -> OE=all 1s)
        let io_pla =
            Pla::parse(".i 1\n.o 2\n.ilb x_in\n.ob z_zero y_one\n.p 1\n- 01\n.e\n").unwrap();
        let io_map = parse_pin_map_json(r#"{"x_in":23,"z_zero":22,"y_one":21}"#).unwrap();
        let io_jed = pla_to_jedec(&io_pla, &cfg, io_map).unwrap();
        // Pin 23 (OLMC0) input-only: S1 (L5809) = 1, OE (L0044) = 0
        assert!(fuse_bit(&io_jed, 5809));
        assert!(!fuse_bit(&io_jed, 44));
        // Pin 22 (OLMC1) constant '0': OE (L0440..L0483) = all 1s, S0=1, S1=1
        for i in 0..44 {
            assert!(fuse_bit(&io_jed, 440 + i));
        }
        assert!(fuse_bit(&io_jed, 5810));
        assert!(fuse_bit(&io_jed, 5811));
    }

    #[test]
    fn gal22v10_sequential_and_invalid_cases() {
        let cfg = TargetDevice::Gal22V10.config();
        let cnt_bytes = include_bytes!("../warp_test/counter.prs");
        let min_pla = crate::minimize_pla(&crate::prs_bytes_to_pla(cnt_bytes).unwrap()).unwrap();
        let pla = Pla::parse(&min_pla).unwrap();
        let map = parse_pin_map_json(
            r#"{"clk":1,"en":13,"count(3)":23,"count(2)":19,"count(1)":18,"count(0)":14}"#,
        )
        .unwrap();
        let jed = pla_to_jedec_with_clocks(&pla, &cfg, map.as_ref(), &["clk".to_string()]).unwrap();
        // Registered outputs (S1=0, S0=1) at OLMCs 0 (23), 4 (19), 5 (18), 9 (14)
        for olmc in [0, 4, 5, 9] {
            assert!(fuse_bit(&jed, 5808 + olmc * 2));
            assert!(!fuse_bit(&jed, 5808 + olmc * 2 + 1));
        }

        // Invalid pins
        assert!(matches!(
            pla_to_jedec(
                &pla,
                &cfg,
                parse_pin_map_json(r#"{"clk":2}"#).unwrap()
            ),
            Err(JedecError::InvalidClockPin { pin: 2, .. })
        ));
        assert!(matches!(
            pla_to_jedec(
                &pla,
                &cfg,
                parse_pin_map_json(r#"{"en":12}"#).unwrap()
            ),
            Err(JedecError::ReservedPowerPin {
                pin: 12,
                kind: "GND",
                ..
            })
        ));
        assert!(matches!(
            pla_to_jedec(
                &pla,
                &cfg,
                parse_pin_map_json(r#"{"en":1}"#).unwrap()
            ),
            Err(JedecError::DuplicatePinAssignment { pin: 1, .. })
        ));
    }

    #[test]
    fn cy37032_both_labs_clocks_and_invalid_cases() {
        let cfg = TargetDevice::Cy37032.config();

        // Adjacent MCs in LAB 1 (Pin 2 [MC1], Pin 3 [MC2]) & extremes in LAB 2 (Pin 24, Pin 43)
        // plus inputs that previously collided on PIM 4 (Pin 13, Pin 6) and PIM 12 (Pin 10, Pin 18).
        let multi = Pla::parse(
            "\
.i 4
.o 4
.ilb i0 i1 i2 i3
.ob y0 y1 y2 y3
.p 6
1000 1100
0100 1100
0010 1010
0001 1001
1100 1000
0011 0100
.e
",
        )
        .unwrap();
        let multi_map = parse_pin_map_json(
            r#"{"i0":13,"i1":6,"i2":10,"i3":18,"y0":2,"y1":3,"y2":24,"y3":43}"#,
        )
        .unwrap();
        let multi_jed = pla_to_jedec(&multi, &cfg, multi_map).unwrap();
        assert_eq!(multi_jed.blocks[0].bits.len(), 15034);
        // Verify all 4 macrocells have POL=AH and OE2=VCC
        for (lab, local_mc) in [(0usize, 0usize), (0, 1), (1, 0), (1, 15)] {
            let lb = lab * 7501;
            assert!(multi_jed.blocks[0].bits[lb + 6978 + local_mc * 7 + 4]);
            assert!(multi_jed.blocks[0].bits[lb + 7090 + local_mc * 3]);
        }

        // All 4 legal global clock pins (10, 13, 32, 35) encode exact CLK2 bits
        let seq = Pla::parse(".i 1\n.o 1\n.ilb d\n.ob q.d\n.p 1\n1 1\n.e\n").unwrap();
        for (clk_pin, expected_clk2) in [
            (10usize, (false, false)),
            (32, (false, true)),
            (13, (true, false)),
            (35, (true, true)),
        ] {
            let m = parse_pin_map_json(&format!(r#"{{"clk":{clk_pin},"d":33,"q.d":2}}"#)).unwrap();
            let j = pla_to_jedec(&seq, &cfg, m).unwrap();
            let bits = &j.blocks[0].bits;
            assert_eq!((bits[6978], bits[6979]), expected_clk2);
            assert_eq!((bits[6980], bits[6981]), (false, false)); // REG2 = D
            assert!(!bits[6983]); // CLK_PT = PIN
        }

        // Pin 33 (IN36) is dedicated input ONLY — must be rejected as CLK!
        assert!(matches!(
            pla_to_jedec(
                &seq,
                &cfg,
                parse_pin_map_json(r#"{"clk":33,"d":10,"q.d":2}"#).unwrap()
            ),
            Err(JedecError::InvalidClockPin { pin: 33, .. })
        ));
        assert!(matches!(
            pla_to_jedec(
                &seq,
                &cfg,
                parse_pin_map_json(r#"{"clk":2,"d":10,"q.d":3}"#).unwrap()
            ),
            Err(JedecError::InvalidClockPin { pin: 2, .. })
        ));

        // Power/NC/input-only outputs rejected
        let comb = Pla::parse(".i 1\n.o 1\n.ilb a\n.ob y\n.p 1\n1 1\n.e\n").unwrap();
        for bad_y in [0usize, 1, 10, 11, 12, 13, 22, 23, 32, 33, 34, 35, 44, 45] {
            let m = parse_pin_map_json(&format!(r#"{{"a":2,"y":{bad_y}}}"#)).unwrap();
            assert!(
                pla_to_jedec(&comb, &cfg, m).is_err(),
                "CY37032 output pin {bad_y} must be rejected"
            );
        }
        assert!(matches!(
            pla_to_jedec(
                &comb,
                &cfg,
                parse_pin_map_json(r#"{"a":14,"y":14}"#).unwrap()
            ),
            Err(JedecError::DuplicatePinAssignment { pin: 14, .. })
        ));
    }

    #[test]
    fn determinism_identical_jedec_across_runs_and_map_orders() {
        let dec_pla =
            crate::minimize_pla(&crate::prs_bytes_to_pla(include_bytes!("../warp_test/decoder_proc.prs")).unwrap())
                .unwrap();
        let cnt_pla =
            crate::minimize_pla(&crate::prs_bytes_to_pla(include_bytes!("../warp_test/counter.prs")).unwrap())
                .unwrap();

        for device in [
            TargetDevice::Gal16V8,
            TargetDevice::Gal22V10,
            TargetDevice::Cy37032,
        ] {
            let cfg = device.config();
            for pla_src in [&dec_pla, &cnt_pla] {
                let pla = Pla::parse(pla_src).unwrap();
                let baseline = pla_to_jedec(&pla, &cfg, None).unwrap().to_jedec_string();
                for _ in 0..20 {
                    let again = pla_to_jedec(&pla, &cfg, None).unwrap().to_jedec_string();
                    assert_eq!(again, baseline, "non-deterministic JEDEC for {:?}", device);
                }
            }
        }

        // Permuted JSON order produces byte-identical output
        let pla = Pla::parse(&dec_pla).unwrap();
        let cfg = TargetDevice::Gal22V10.config();
        let j1 = pla_to_jedec(
            &pla,
            &cfg,
            parse_pin_map_json(r#"{"en":2,"sel[1]":3,"sel[0]":4,"y0":23,"y1":22,"y2":21,"y3":20}"#)
                .unwrap(),
        )
        .unwrap()
        .to_jedec_string();
        let j2 = pla_to_jedec(
            &pla,
            &cfg,
            parse_pin_map_json(r#"{"y3":20,"sel[0]":4,"y1":22,"en":2,"y0":23,"sel[1]":3,"y2":21}"#)
                .unwrap(),
        )
        .unwrap()
        .to_jedec_string();
        assert_eq!(j1, j2);
    }
}
