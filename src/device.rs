//! Target PLD/CPLD device definitions and physical pin-to-fusemap geometry.
//!
//! Pure Rust, `wasm32-unknown-unknown` compatible.
//!
//! Pinout, AND-array column interleaving, fuse addresses, and PIM routing tables
//! are verified against Cypress Warp official device files (`pld.drc`, `pld.phy`,
//! `pld.opt`, `c32p44.drc`, `c32p44.phy`, `c32p44.fit`).

use crate::jedec::JedecError;

/// Supported programmable logic target architectures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetDevice {
    /// Standard Lattice GAL16V8 (20-pin DIP, 16 array inputs, 8 OLMCs, 2194 fuses, `*F0*`).
    Gal16V8,
    /// Generic Lattice/standard GAL22V10 (24-pin DIP, 22 inputs, 10 OLMCs, 5828 fuses, `*F0*`).
    Gal22V10,
    /// Cypress Ultra37000 CY37032VP44 (44-pin PLCC, 37 logical pins, 32 macrocells, 15034 fuses, `*F1*`).
    Cy37032,
}

/// Operating mode of a Lattice GAL16V8 device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gal16V8Mode {
    /// Simple combinational mode (`SYN = 1, AC0 = 0`, `C16V8B`).
    /// Pins 1 and 11 are general inputs; pins 15 and 16 have no input feedback.
    Simple,
    /// Complex combinational mode (`SYN = 1, AC0 = 1`, `C16V8A`).
    /// Pins 1 and 11 are general inputs; pins 12 and 19 have no input feedback.
    Complex,
    /// Registered mode (`SYN = 0, AC0 = 1`, `C16V8C`).
    /// Pin 1 is dedicated `CLK`, pin 11 is dedicated `/OE` (neither enters the AND array).
    Registered,
}

impl Gal16V8Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Simple => "Simple",
            Self::Complex => "Complex",
            Self::Registered => "Registered",
        }
    }
}

/// Electrical role of a physical package pin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinRole {
    Clock,
    OutputEnable,
    DedicatedInput,
    IoMacrocell,
    Gnd,
    Vcc,
    Nc,
}

impl PinRole {
    pub fn as_power_or_nc_label(self) -> Option<&'static str> {
        match self {
            Self::Gnd => Some("GND"),
            Self::Vcc => Some("VCC"),
            Self::Nc => Some("NC"),
            _ => None,
        }
    }
}

impl TargetDevice {
    /// Parse a device identifier string from the frontend or CLI.
    pub fn from_name(name: &str) -> Result<Self, JedecError> {
        let normalized = name.trim().to_ascii_uppercase();
        match normalized.as_str() {
            "GAL16V8" | "16V8" | "PALCE16V8" | "C16V8" => Ok(Self::Gal16V8),
            "" | "DEFAULT" | "GAL22V10" | "22V10" | "PALCE22V10" | "C22V10" => Ok(Self::Gal22V10),
            "CY37032" | "CY37032VP44" | "CY37032P44" | "C32P44" | "ULTRA37000" => {
                Ok(Self::Cy37032)
            }
            _ => Err(JedecError::UnsupportedDevice(name.to_string())),
        }
    }

    /// Return the [`DeviceConfig`] for this target architecture.
    pub fn config(self) -> DeviceConfig {
        match self {
            Self::Gal16V8 => DeviceConfig::gal16v8(),
            Self::Gal22V10 => DeviceConfig::gal22v10(),
            Self::Cy37032 => DeviceConfig::cy37032(),
        }
    }
}

/// Parameterized target device fuse-map geometry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceConfig {
    /// Target device family.
    pub target: TargetDevice,
    /// Device part name (e.g. `"GAL22V10"`, `"CY37032VP44"`).
    pub name: String,
    /// Logical pin count written to `*QP`.
    pub pins: usize,
    /// Physical package pin count (e.g. 20 for DIP-20, 24 for DIP-24, 44 for PLCC-44).
    pub package_pins: usize,
    /// Maximum logic inputs available to the AND array.
    pub max_inputs: usize,
    /// Maximum output macrocells.
    pub max_outputs: usize,
    /// Total number of programmable fuses (`*QF`).
    pub total_fuses: usize,
    /// Default unprogrammed fuse state (`false` = `*F0*`, `true` = `*F1*`).
    pub default_fuse: bool,
    /// Number of columns per product-term row (`2 * array_inputs`).
    pub cols_per_term: usize,
    /// Number of logic product-term rows per output macrocell.
    pub terms_per_output: Vec<usize>,
    /// Starting fuse address of each output macrocell's product-term block (or OE row on GAL22V10).
    pub output_base_fuse: Vec<usize>,
    /// Starting fuse address of the macrocell configuration bits.
    pub config_base_fuse: usize,
}

impl DeviceConfig {
    /// Resolve a [`DeviceConfig`] from a device name.
    pub fn from_name(name: &str) -> Result<Self, JedecError> {
        Ok(TargetDevice::from_name(name)?.config())
    }

    /// Standard Lattice GAL16V8 geometry (20-pin DIP, 16 AND-array inputs, 8 OLMCs, 2194 fuses, `*F0*`):
    /// - `L0000..=L2047`: 8 OLMCs (Pins 19..=12) × 8 PTs × 32 cols = 2048 fuses
    /// - `L2048..=L2055`: XOR / POL bits (8 fuses, 1 = active-high)
    /// - `L2056..=L2119`: UES / Signature (64 fuses)
    /// - `L2120..=L2127`: AC1 bits (8 fuses: Simple `0=OUT,1=INP`; Registered `0=D-FF,1=COMB`)
    /// - `L2128..=L2191`: PTD / PTCONNECT power-down bits (64 fuses, `1=enabled`)
    /// - `L2192`: SYN (`CG0`)
    /// - `L2193`: AC0 (`CG1`)
    pub fn gal16v8() -> Self {
        let max_inputs = 16;
        let cols_per_term = max_inputs * 2; // 32
        let terms_per_output = vec![8; 8];
        let output_base_fuse: Vec<usize> = (0..8).map(|olmc| olmc * 8 * cols_per_term).collect();
        let config_base_fuse = 2048;
        let total_fuses = 2194;

        Self {
            target: TargetDevice::Gal16V8,
            name: "GAL16V8".to_string(),
            pins: 20,
            package_pins: 20,
            max_inputs,
            max_outputs: terms_per_output.len(),
            total_fuses,
            default_fuse: false,
            cols_per_term,
            terms_per_output,
            output_base_fuse,
            config_base_fuse,
        }
    }

    /// Standard generic GAL22V10 geometry (24-pin DIP, 22 inputs, 10 OLMCs, 5828 fuses, `*F0*`):
    /// - `L0000..=L0043`: AR (asynchronous reset) row
    /// - `L0044..=L5763`: 10 OLMCs (Pins 23..=14), each `1` OE row + `[8,10,12,14,16,16,14,12,10,8]` logic PT rows
    /// - `L5764..=L5807`: SP (synchronous preset) row
    /// - `L5808..=L5827`: S0 (POL: `0=AL,1=AH`) / S1 (REG: `0=D-FF,1=COMB`) pairs for Pins 23..=14
    pub fn gal22v10() -> Self {
        let max_inputs = 22;
        let cols_per_term = max_inputs * 2; // 44
        let terms_per_output = vec![8, 10, 12, 14, 16, 16, 14, 12, 10, 8];

        let mut output_base_fuse = Vec::with_capacity(terms_per_output.len());
        let mut cursor = cols_per_term; // skip AR row (row 0)
        for &pts in &terms_per_output {
            output_base_fuse.push(cursor);
            cursor += (1 + pts) * cols_per_term;
        }
        let config_base_fuse = cursor + cols_per_term; // 5808 (after SP row at 5764)
        let total_fuses = config_base_fuse + terms_per_output.len() * 2; // 5828

        Self {
            target: TargetDevice::Gal22V10,
            name: "GAL22V10".to_string(),
            pins: 24,
            package_pins: 24,
            max_inputs,
            max_outputs: terms_per_output.len(),
            total_fuses,
            default_fuse: false,
            cols_per_term,
            terms_per_output,
            output_base_fuse,
            config_base_fuse,
        }
    }

    /// Cypress Ultra37000 `CY37032VP44` geometry derived from `c32p44.phy` and `c32p44.fit`:
    /// - `*QP37*`, `*QF15034*`, `*F1*`
    /// - 2 LABs × 7501 fuses (`0..7501` and `7501..15002`), 16 macrocells/LAB (32 total)
    /// - 80 PTM product terms per LAB × 78 columns (39 PIM inputs × 2 polarities) = 6240 fuses/LAB
    /// - 5 dedicated product terms per macrocell
    /// - Global / I/O config at `15002..15034`
    pub fn cy37032() -> Self {
        const LAB_STRIDE: usize = 7501;
        const PTS_PER_MC: usize = 5;
        const COLS_PER_TERM: usize = 78;

        let terms_per_output = vec![PTS_PER_MC; 32];
        let mut output_base_fuse = Vec::with_capacity(32);
        for mc in 0..32 {
            let lab = mc / 16;
            let local_mc = mc % 16;
            output_base_fuse.push(lab * LAB_STRIDE + local_mc * PTS_PER_MC * COLS_PER_TERM);
        }

        Self {
            target: TargetDevice::Cy37032,
            name: "CY37032VP44".to_string(),
            pins: 37,
            package_pins: 44,
            max_inputs: 37,
            max_outputs: 32,
            total_fuses: 15034,
            default_fuse: true,
            cols_per_term: COLS_PER_TERM,
            terms_per_output,
            output_base_fuse,
            config_base_fuse: 6978, // LAB 1 macrocell config base (LAB 2 = +7501)
        }
    }

    /// Return the electrical role of a 1-based physical package pin, or `None` if out of range.
    pub fn pin_role(&self, pin: usize, gal16v8_mode: Gal16V8Mode) -> Option<PinRole> {
        match self.target {
            TargetDevice::Gal16V8 => match pin {
                1 => Some(if gal16v8_mode == Gal16V8Mode::Registered {
                    PinRole::Clock
                } else {
                    PinRole::DedicatedInput
                }),
                2..=9 => Some(PinRole::DedicatedInput),
                10 => Some(PinRole::Gnd),
                11 => Some(if gal16v8_mode == Gal16V8Mode::Registered {
                    PinRole::OutputEnable
                } else {
                    PinRole::DedicatedInput
                }),
                12..=19 => Some(PinRole::IoMacrocell),
                20 => Some(PinRole::Vcc),
                _ => None,
            },
            TargetDevice::Gal22V10 => match pin {
                1 => Some(PinRole::Clock),
                2..=11 | 13 => Some(PinRole::DedicatedInput),
                12 => Some(PinRole::Gnd),
                14..=23 => Some(PinRole::IoMacrocell),
                24 => Some(PinRole::Vcc),
                _ => None,
            },
            TargetDevice::Cy37032 => match pin {
                1 | 12 | 23 | 34 => Some(PinRole::Gnd),
                22 | 44 => Some(PinRole::Vcc),
                11 => Some(PinRole::Nc),
                10 | 13 | 32 | 35 => Some(PinRole::Clock),
                33 => Some(PinRole::DedicatedInput), // Logical 36: dedicated input only, NOT global CLK
                2..=9 | 14..=21 | 24..=31 | 36..=43 => Some(PinRole::IoMacrocell),
                _ => None,
            },
        }
    }

    /// Physical package pins capable of driving the global clock network.
    pub fn dedicated_clock_pins(&self) -> &'static [usize] {
        match self.target {
            TargetDevice::Gal16V8 => &[1],
            TargetDevice::Gal22V10 => &[1],
            TargetDevice::Cy37032 => &[10, 13, 32, 35],
        }
    }

    /// Map a physical package pin number (1-based) to an AND-array input column (0-based),
    /// using `Gal16V8Mode::Simple` when targeting a GAL16V8.
    pub fn pin_to_input_col(&self, pin: usize) -> Option<usize> {
        self.pin_to_input_col_for_mode(pin, Gal16V8Mode::Simple)
    }

    /// Map a physical package pin number (1-based) to an AND-array input column (0-based)
    /// for the active [`Gal16V8Mode`], matching Cypress `pld.drc` interleaving.
    pub fn pin_to_input_col_for_mode(&self, pin: usize, mode: Gal16V8Mode) -> Option<usize> {
        match self.target {
            TargetDevice::Gal16V8 => {
                let col = match mode {
                    // C16V8B (`pld.drc`): 2, 1, 3, 19, 4, 18, 5, 17, 6, 14, 7, 13, 8, 12, 9, 11
                    // Pins 15 and 16 have NO input feedback in Simple mode.
                    Gal16V8Mode::Simple => match pin {
                        2 => Some(0),
                        1 => Some(1),
                        3 => Some(2),
                        19 => Some(3),
                        4 => Some(4),
                        18 => Some(5),
                        5 => Some(6),
                        17 => Some(7),
                        6 => Some(8),
                        14 => Some(9),
                        7 => Some(10),
                        13 => Some(11),
                        8 => Some(12),
                        12 => Some(13),
                        9 => Some(14),
                        11 => Some(15),
                        _ => None,
                    },
                    // C16V8A (`pld.drc`): 2, 1, 3, 18, 4, 17, 5, 16, 6, 15, 7, 14, 8, 13, 9, 11
                    // Pins 12 and 19 have NO input feedback in Complex mode.
                    Gal16V8Mode::Complex => match pin {
                        2 => Some(0),
                        1 => Some(1),
                        3 => Some(2),
                        18 => Some(3),
                        4 => Some(4),
                        17 => Some(5),
                        5 => Some(6),
                        16 => Some(7),
                        6 => Some(8),
                        15 => Some(9),
                        7 => Some(10),
                        14 => Some(11),
                        8 => Some(12),
                        13 => Some(13),
                        9 => Some(14),
                        11 => Some(15),
                        _ => None,
                    },
                    // C16V8C (`pld.drc`): 2, 19, 3, 18, 4, 17, 5, 16, 6, 15, 7, 14, 8, 13, 9, 12
                    // Pin 1 (CLK) and Pin 11 (/OE) are dedicated control pins.
                    Gal16V8Mode::Registered => match pin {
                        2 => Some(0),
                        19 => Some(1),
                        3 => Some(2),
                        18 => Some(3),
                        4 => Some(4),
                        17 => Some(5),
                        5 => Some(6),
                        16 => Some(7),
                        6 => Some(8),
                        15 => Some(9),
                        7 => Some(10),
                        14 => Some(11),
                        8 => Some(12),
                        13 => Some(13),
                        9 => Some(14),
                        12 => Some(15),
                        _ => None,
                    },
                }?;
                (col < self.max_inputs).then_some(col)
            }
            TargetDevice::Gal22V10 => {
                // C22V10 (`pld.drc`): interleaved pairs
                // 1, 23, 2, 22, 3, 21, 4, 20, 5, 19, 6, 18, 7, 17, 8, 16, 9, 15, 10, 14, 11, 13
                let col = match pin {
                    1..=11 => Some((pin - 1) * 2),
                    14..=23 => Some((23 - pin) * 2 + 1),
                    13 => Some(21),
                    _ => None,
                }?;
                (col < self.max_inputs).then_some(col)
            }
            TargetDevice::Cy37032 => match pin {
                2..=9 => Some(pin - 2),
                14..=21 => Some(8 + (pin - 14)),
                24..=31 => Some(16 + (pin - 24)),
                36..=43 => Some(24 + (pin - 36)),
                10 => Some(32),
                13 => Some(33),
                32 => Some(34),
                33 => Some(35),
                35 => Some(36),
                _ => None,
            },
        }
    }

    /// Map a physical package pin number (1-based) to an output macrocell index (0-based).
    pub fn pin_to_output_olmc(&self, pin: usize) -> Option<usize> {
        match self.target {
            TargetDevice::Gal16V8 => {
                if (12..=19).contains(&pin) {
                    let olmc = 19 - pin;
                    (olmc < self.max_outputs).then_some(olmc)
                } else {
                    None
                }
            }
            TargetDevice::Gal22V10 => {
                if (14..=23).contains(&pin) {
                    let olmc = 23 - pin;
                    (olmc < self.max_outputs).then_some(olmc)
                } else {
                    None
                }
            }
            TargetDevice::Cy37032 => match pin {
                2..=9 => Some(pin - 2),
                14..=21 => Some(8 + (pin - 14)),
                24..=31 => Some(16 + (pin - 24)),
                36..=43 => Some(24 + (pin - 36)),
                _ => None,
            },
        }
    }

    /// Inverse of [`Self::pin_to_output_olmc`]: map a 0-based OLMC/MC index to its physical pin.
    pub fn output_olmc_to_pin(&self, olmc: usize) -> Option<usize> {
        match self.target {
            TargetDevice::Gal16V8 => (olmc < 8).then_some(19 - olmc),
            TargetDevice::Gal22V10 => (olmc < 10).then_some(23 - olmc),
            TargetDevice::Cy37032 => match olmc {
                0..=7 => Some(2 + olmc),
                8..=15 => Some(14 + (olmc - 8)),
                16..=23 => Some(24 + (olmc - 16)),
                24..=31 => Some(36 + (olmc - 24)),
                _ => None,
            },
        }
    }

    /// Deterministic priority order for auto-assigning input signals,
    /// placing dedicated input pins before I/O macrocell pins and reserving
    /// clock/OE control pins when sequential.
    pub fn default_input_pins(&self, mode: Gal16V8Mode, sequential: bool) -> &'static [usize] {
        match self.target {
            TargetDevice::Gal16V8 => match mode {
                Gal16V8Mode::Simple => {
                    &[2, 3, 4, 5, 6, 7, 8, 9, 1, 11, 19, 18, 17, 14, 13, 12]
                }
                Gal16V8Mode::Complex => {
                    &[2, 3, 4, 5, 6, 7, 8, 9, 1, 11, 18, 17, 16, 15, 14, 13]
                }
                Gal16V8Mode::Registered => {
                    &[2, 3, 4, 5, 6, 7, 8, 9, 19, 18, 17, 16, 15, 14, 13, 12]
                }
            },
            TargetDevice::Gal22V10 => {
                if sequential {
                    &[
                        2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 23, 22, 21, 20, 19, 18, 17, 16, 15,
                        14,
                    ]
                } else {
                    &[
                        2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 1, 23, 22, 21, 20, 19, 18, 17, 16,
                        15, 14,
                    ]
                }
            }
            TargetDevice::Cy37032 => &[
                10, 13, 32, 33, 35, 2, 3, 4, 5, 6, 7, 8, 9, 14, 15, 16, 17, 18, 19, 20, 21, 24,
                25, 26, 27, 28, 29, 30, 31, 36, 37, 38, 39, 40, 41, 42, 43,
            ],
        }
    }

    /// Deterministic priority order for auto-assigning output macrocell pins.
    pub fn default_output_pins(&self) -> &'static [usize] {
        match self.target {
            TargetDevice::Gal16V8 => &[19, 18, 17, 16, 15, 14, 13, 12],
            TargetDevice::Gal22V10 => &[23, 22, 21, 20, 19, 18, 17, 16, 15, 14],
            TargetDevice::Cy37032 => &[
                2, 3, 4, 5, 6, 7, 8, 9, 14, 15, 16, 17, 18, 19, 20, 21, 24, 25, 26, 27, 28, 29,
                30, 31, 36, 37, 38, 39, 40, 41, 42, 43,
            ],
        }
    }

    /// Exact `CY37032VP44` PIM interconnect candidates `(mux_bit, pim_channels)` for a
    /// 0-based input column (`0..37`), extracted directly from Cypress `c32p44.fit`.
    ///
    /// Both LAB 1 and LAB 2 share identical relative PIM channel connectivity.
    /// `col 32` (Pin 10) lists channel `12` first and `col 33` (Pin 13) lists channel `4`
    /// first to preserve bit-exact equivalence with `c37kfit.exe` (`warp_test/test.jed`, `*CFD21*`).
    pub fn cy37032_pim_candidates(col: usize) -> Option<(usize, &'static [usize])> {
        match col {
            // I/O Macrocells (Logical 1..=32)
            0 => Some((2, &[1, 17, 23, 34])),
            1 => Some((2, &[3, 10, 21, 35])),
            2 => Some((2, &[6, 13, 18, 32])),
            3 => Some((2, &[8, 15, 25, 27])),
            4 => Some((3, &[1, 16, 22, 33])),
            5 => Some((3, &[3, 9, 20, 34, 36])),
            6 => Some((3, &[6, 12, 26, 29])),
            7 => Some((3, &[8, 14, 24, 28])),
            8 => Some((3, &[7, 13, 25, 30])),
            9 => Some((3, &[5, 11, 18, 35, 38])),
            10 => Some((3, &[2, 17, 21, 31])),
            11 => Some((3, &[0, 15, 23, 32])),
            12 => Some((2, &[7, 14, 26, 28, 38])),
            13 => Some((2, &[5, 12, 19, 30, 36])),
            14 => Some((2, &[2, 9, 22, 29])),
            15 => Some((2, &[0, 16, 24, 33, 37])),
            16 => Some((5, &[8, 12, 22, 27, 36])),
            17 => Some((5, &[6, 10, 24, 29])),
            18 => Some((5, &[3, 16, 18, 32, 37])),
            19 => Some((5, &[1, 14, 20, 31, 38])),
            20 => Some((4, &[8, 13, 23, 31, 37])),
            21 => Some((4, &[6, 11, 25, 27])),
            22 => Some((4, &[3, 17, 19, 33, 38])),
            23 => Some((4, &[1, 15, 21, 28, 36])),
            24 => Some((4, &[0, 14, 22, 29])),
            25 => Some((4, &[2, 16, 20, 32])),
            26 => Some((4, &[5, 10, 26, 34])),
            27 => Some((4, &[7, 12, 24, 35])),
            28 => Some((5, &[0, 13, 21, 35])),
            29 => Some((5, &[2, 15, 19, 33])),
            30 => Some((5, &[5, 9, 25, 28])),
            31 => Some((5, &[7, 11, 23, 30])),
            // Dedicated Inputs / Clocks (Logical 33..=37: PLCC-44 Pins 10, 13, 32, 33, 35)
            32 => Some((1, &[12, 4, 21, 27])),
            33 => Some((3, &[4, 10, 19, 27, 37])),
            34 => Some((4, &[4, 9, 18, 30])),
            35 => Some((5, &[4, 17, 26, 34])),
            36 => Some((6, &[4, 16, 25, 33])),
            _ => None,
        }
    }

    /// Map a 0-based `Cy37032` AND-array input column to its primary `(pim_channel, mux_bit)`
    /// in the LAB PIM interconnect array (`L7149` / `L14650`).
    pub fn input_col_to_pim(&self, col: usize) -> (usize, usize) {
        if let Some((mux_bit, channels)) = Self::cy37032_pim_candidates(col) {
            (channels[0], mux_bit)
        } else {
            (col % 39, col % 8)
        }
    }

    /// Return the CY37032 `CLK2` 2-bit fuse encoding (`c32p44.phy`: `CLK2 [ 33 | 35 | 34 | 37 ]`)
    /// for a PLCC-44 global clock package pin.
    pub fn cy37032_clk2_bits(pin: usize) -> Option<(bool, bool)> {
        match pin {
            10 => Some((false, false)), // logical 33 (CLK0)
            32 => Some((false, true)),  // logical 35 (CLK2)
            13 => Some((true, false)),  // logical 34 (CLK1)
            35 => Some((true, true)),   // logical 37 (CLK3)
            _ => None,
        }
    }
}
