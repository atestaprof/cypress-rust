/**
 * WarpPLD Studio — Pure JS Berkeley .pla Syntax Highlighter & SOP Equation Parser
 * Zero external dependencies. Preserves exact character metrics for textarea overlay sync.
 */

export function escapeHtml(str) {
  return String(str ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function highlightCubeBits(bits, isOutput) {
  let out = "";
  for (let i = 0; i < bits.length; i++) {
    const ch = bits[i];
    if (isOutput) {
      if (ch === "1") out += '<span class="tok-out-1">1</span>';
      else if (ch === "0") out += '<span class="tok-out-0">0</span>';
      else if (ch === "-") out += '<span class="tok-bit-dc">-</span>';
      else out += escapeHtml(ch);
    } else {
      if (ch === "1") out += '<span class="tok-bit-1">1</span>';
      else if (ch === "0") out += '<span class="tok-bit-0">0</span>';
      else if (ch === "-") out += '<span class="tok-bit-dc">-</span>';
      else out += escapeHtml(ch);
    }
  }
  return out;
}

function highlightPlaLine(rawLine) {
  if (!rawLine) return "";

  const hashIdx = rawLine.indexOf("#");
  const codePart = hashIdx >= 0 ? rawLine.slice(0, hashIdx) : rawLine;
  const commentPart = hashIdx >= 0 ? rawLine.slice(hashIdx) : "";

  let html = "";
  const trimmed = codePart.trim();

  if (trimmed.length === 0) {
    html = escapeHtml(codePart);
  } else if (trimmed.startsWith(".")) {
    // Directive line: preserve exact leading/internal whitespace
    const m = codePart.match(/^(\s*)(\.[A-Za-z0-9_]+)(.*)$/);
    if (m) {
      const [, lead, dir, rest] = m;
      const isLabelDir = dir === ".ilb" || dir === ".ob";
      const restHtml = rest.replace(/(\S+)/g, (tok) => {
        if (isLabelDir) return `<span class="tok-label">${escapeHtml(tok)}</span>`;
        return `<span class="tok-num">${escapeHtml(tok)}</span>`;
      });
      html = `${escapeHtml(lead)}<span class="tok-directive">${escapeHtml(dir)}</span>${restHtml}`;
    } else {
      html = escapeHtml(codePart);
    }
  } else {
    // Cube row: <in_bits><spaces><out_bits><trailing>
    const m = codePart.match(/^(\s*)([01\-~]+)(\s+)([01\-~]+)(.*)$/);
    if (m) {
      const [, lead, inBits, midWs, outBits, tail] = m;
      html =
        escapeHtml(lead) +
        highlightCubeBits(inBits, false) +
        escapeHtml(midWs) +
        highlightCubeBits(outBits, true) +
        escapeHtml(tail);
    } else {
      html = escapeHtml(codePart);
    }
  }

  if (commentPart) {
    html += `<span class="tok-comment">${escapeHtml(commentPart)}</span>`;
  }
  return html;
}

/**
 * Highlights a full Berkeley .pla document. Appends a trailing space on final newline
 * so the synchronized <pre> height matches <textarea> scroll height identically.
 */
export function highlightPla(plaText) {
  const text = String(plaText ?? "");
  const lines = text.split("\n");
  const highlighted = lines.map(highlightPlaLine).join("\n");
  return text.endsWith("\n") ? `${highlighted} ` : highlighted;
}

export function buildLineNumbers(text) {
  const count = Math.max(1, String(text ?? "").split("\n").length);
  const nums = new Array(count);
  for (let i = 0; i < count; i++) {
    nums[i] = String(i + 1);
  }
  return nums.join("\n");
}

/**
 * Computes exact per-output product-term counts and basic dimensions from a .pla text.
 */
export function analyzePla(plaText) {
  let nin = 0;
  let nout = 0;
  let ilb = null;
  let ob = null;
  const cubeRows = [];

  for (const rawLine of String(plaText ?? "").split("\n")) {
    const line = rawLine.split("#")[0].trim();
    if (!line) continue;
    if (line.startsWith(".")) {
      const parts = line.split(/\s+/);
      if (parts[0] === ".i" && parts[1]) nin = parseInt(parts[1], 10) || 0;
      else if (parts[0] === ".o" && parts[1]) nout = parseInt(parts[1], 10) || 0;
      else if (parts[0] === ".ilb") ilb = parts.slice(1);
      else if (parts[0] === ".ob") ob = parts.slice(1);
    } else {
      const parts = line.split(/\s+/);
      if (parts.length >= 2) {
        cubeRows.push({ inBits: parts[0], outBits: parts[1] });
      }
    }
  }

  const inputs = Array.from({ length: nin }, (_, i) => (ilb && ilb[i] ? ilb[i] : `in${i}`));
  const outputs = Array.from({ length: nout }, (_, i) => (ob && ob[i] ? ob[i] : `out${i}`));
  const ptsByOutput = {};
  for (let o = 0; o < nout; o++) {
    let count = 0;
    for (const row of cubeRows) {
      if (row.outBits[o] === "1") count++;
    }
    ptsByOutput[outputs[o]] = count;
  }

  return {
    nin,
    nout,
    inputs,
    outputs,
    cubeCount: cubeRows.length,
    ptsByOutput,
  };
}

/**
 * Parses the deterministic SOP equation output of `pla_to_eqn_wasm`:
 *   y = (a & !b) | c;
 *   q.d = !rst & d;
 *   z = 0;
 */
export function parseSopEquations(eqnText) {
  const equations = [];
  const lines = String(eqnText ?? "")
    .split("\n")
    .map((l) => l.trim())
    .filter(Boolean);

  for (const line of lines) {
    const eqIdx = line.indexOf("=");
    if (eqIdx < 0) continue;

    const output = line.slice(0, eqIdx).trim();
    const rhs = line.slice(eqIdx + 1).replace(/;\s*$/, "").trim();
    const isRegistered = output.toLowerCase().endsWith(".d");
    const baseName = isRegistered ? output.slice(0, -2) : output;

    if (rhs === "0" || rhs === "1") {
      equations.push({
        output,
        baseName,
        isRegistered,
        rawLine: line,
        constant: rhs,
        terms: [],
        inputsUsed: [],
      });
      continue;
    }

    const rawTerms = rhs
      .split("|")
      .map((t) => t.trim().replace(/^\((.*)\)$/, "$1").trim())
      .filter(Boolean);

    const inputsSet = new Set();
    const terms = rawTerms.map((rawTerm) => {
      const literals = rawTerm
        .split("&")
        .map((lit) => lit.trim())
        .filter(Boolean)
        .map((lit) => {
          const inverted = lit.startsWith("!");
          const name = inverted ? lit.slice(1).trim() : lit;
          inputsSet.add(name);
          return { name, inverted, raw: lit };
        });
      return { raw: rawTerm, literals };
    });

    equations.push({
      output,
      baseName,
      isRegistered,
      rawLine: line,
      constant: null,
      terms,
      inputsUsed: Array.from(inputsSet),
    });
  }

  return equations;
}

/**
 * Formats a parsed SOP equation into syntax-highlighted HTML for equation cards.
 */
export function renderSopExprHtml(eq) {
  if (!eq) return "";
  if (eq.constant !== null) {
    const label = eq.constant === "1" ? "1 (Constante VCC)" : "0 (Constante GND)";
    return `<span class="sop-const">${escapeHtml(label)}</span>`;
  }

  return eq.terms
    .map((term, idx) => {
      const litsHtml = term.literals
        .map((lit) =>
          lit.inverted
            ? `<span class="sop-not">!</span>${escapeHtml(lit.name)}`
            : escapeHtml(lit.name)
        )
        .join(`<span class="sop-op">&amp;</span>`);
      const wrapped = term.literals.length > 1 && eq.terms.length > 1 ? `(${litsHtml})` : litsHtml;
      return `<span class="sop-term" data-term-index="${idx}" title="Término producto PT${idx + 1}: ${escapeHtml(term.raw)}">${wrapped}</span>`;
    })
    .join(`<span class="sop-or">|</span>`);
}
