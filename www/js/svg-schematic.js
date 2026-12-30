/**
 * WarpPLD Studio — Interactive Pure-SVG Logic Gate Schematic Generator
 * Renders NOT, AND, OR and optional D-FF (for .d sequential outputs) directly
 * from minimized SOP equations produced by `pla_to_eqn_wasm`.
 */

const SVG_NS = "http://www.w3.org/2000/svg";

function el(tag, attrs = {}, parent = null) {
  const node = document.createElementNS(SVG_NS, tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (v !== undefined && v !== null) {
      node.setAttribute(k, String(v));
    }
  }
  if (parent) parent.appendChild(node);
  return node;
}

function addText(parent, x, y, text, attrs = {}) {
  const t = el("text", { x, y, ...attrs }, parent);
  t.textContent = text;
  return t;
}

/**
 * Draws an ANSI AND gate centered vertically around cy, spanning [x, x + w].
 */
function drawAndGate(parent, x, cy, w, h, label) {
  const top = cy - h / 2;
  const bot = cy + h / 2;
  const r = h / 2;
  const bodyRight = x + w - r;
  const d = `M ${x} ${top} L ${bodyRight} ${top} A ${r} ${r} 0 0 1 ${bodyRight} ${bot} L ${x} ${bot} Z`;
  el("path", {
    d,
    class: "gate-body",
    fill: "var(--svg-gate-fill)",
    stroke: "var(--svg-gate-stroke)",
    "stroke-width": 1.8,
  }, parent);
  addText(parent, x + w * 0.44, cy + 4, label, {
    fill: "var(--svg-gate-text)",
    "font-family": "var(--font-mono)",
    "font-size": 10.5,
    "font-weight": 700,
    "text-anchor": "middle",
  });
}

/**
 * Draws an ANSI OR gate centered vertically around cy, spanning [x, x + w].
 */
function drawOrGate(parent, x, cy, w, h) {
  const top = cy - h / 2;
  const bot = cy + h / 2;
  const tipX = x + w;
  const curveIn = Math.min(14, w * 0.22);
  const d = [
    `M ${x} ${top}`,
    `Q ${x + w * 0.56} ${top} ${tipX} ${cy}`,
    `Q ${x + w * 0.56} ${bot} ${x} ${bot}`,
    `Q ${x + curveIn} ${cy} ${x} ${top}`,
    "Z",
  ].join(" ");
  el("path", {
    d,
    class: "gate-body",
    fill: "var(--svg-gate-fill)",
    stroke: "var(--svg-gate-or-stroke)",
    "stroke-width": 2,
  }, parent);
  addText(parent, x + w * 0.48, cy + 4, "OR", {
    fill: "var(--svg-gate-text)",
    "font-family": "var(--font-mono)",
    "font-size": 11.5,
    "font-weight": 700,
    "text-anchor": "middle",
  });
}

/**
 * Draws a compact downward-pointing ANSI NOT gate centered at (cx, yTop..yTop+18).
 */
function drawNotGateDown(parent, cx, yTop) {
  const h = 15;
  const halfW = 7;
  const d = `M ${cx - halfW} ${yTop} L ${cx + halfW} ${yTop} L ${cx} ${yTop + h} Z`;
  el("path", {
    d,
    class: "gate-body",
    fill: "var(--svg-gate-fill)",
    stroke: "var(--svg-wire-inv)",
    "stroke-width": 1.5,
  }, parent);
  el("circle", {
    cx,
    cy: yTop + h + 3.2,
    r: 3,
    fill: "var(--svg-bg)",
    stroke: "var(--svg-wire-inv)",
    "stroke-width": 1.5,
  }, parent);
}

/**
 * Draws a D Flip-Flop block for sequential `.d` outputs.
 */
function drawDffStage(parent, x, cy, w, h, clkName) {
  const top = cy - h / 2;
  el("rect", {
    x,
    y: top,
    width: w,
    height: h,
    rx: 7,
    class: "gate-body",
    fill: "var(--svg-gate-fill)",
    stroke: "var(--svg-gate-dff-stroke)",
    "stroke-width": 2,
  }, parent);

  addText(parent, x + 10, cy - 10, "D", {
    fill: "var(--svg-gate-text)",
    "font-family": "var(--font-mono)",
    "font-size": 11,
    "font-weight": 700,
  });

  addText(parent, x + w - 12, cy - 10, "Q", {
    fill: "var(--svg-gate-text)",
    "font-family": "var(--font-mono)",
    "font-size": 11,
    "font-weight": 700,
    "text-anchor": "end",
  });

  addText(parent, x + w / 2, top + 16, "D-FF", {
    fill: "var(--svg-gate-dff-stroke)",
    "font-family": "var(--font-mono)",
    "font-size": 10.5,
    "font-weight": 700,
    "text-anchor": "middle",
  });

  // Clock triangle at bottom-left
  const clkY = top + h - 18;
  el("path", {
    d: `M ${x} ${clkY - 6} L ${x + 10} ${clkY} L ${x} ${clkY + 6}`,
    fill: "none",
    stroke: "var(--svg-block-clk-stroke)",
    "stroke-width": 1.7,
  }, parent);
  addText(parent, x + 14, clkY + 4, clkName || "CLK", {
    fill: "var(--svg-block-clk-stroke)",
    "font-family": "var(--font-mono)",
    "font-size": 9.5,
    "font-weight": 700,
  });

  // External CLK stub
  el("line", {
    x1: x - 26,
    y1: clkY,
    x2: x,
    y2: clkY,
    stroke: "var(--svg-block-clk-stroke)",
    "stroke-width": 1.7,
    "stroke-dasharray": "4 3",
  }, parent);
}

/**
 * Renders the complete interactive logic gate schematic into `container`.
 *
 * @param {HTMLElement} container
 * @param {object} eq - Parsed SOP equation from `parseSopEquations`
 * @param {object} options - { clockName, onStatus }
 * @returns {SVGSVGElement | null}
 */
export function renderLogicSchematic(container, eq, options = {}) {
  container.innerHTML = "";
  const onStatus = typeof options.onStatus === "function" ? options.onStatus : () => {};

  if (!eq) {
    const empty = document.createElement("div");
    empty.className = "panel-meta";
    empty.style.padding = "2rem";
    empty.style.textAlign = "center";
    empty.textContent = "Minimiza un archivo .pla o .prs para generar el esquemático de compuertas.";
    container.appendChild(empty);
    return null;
  }

  const clockName = options.clockName || "CLK";

  // ------------------------------------------------------------------
  // Degenerate case: Constant 0 (GND) or 1 (VCC)
  // ------------------------------------------------------------------
  if (eq.constant !== null) {
    const width = eq.isRegistered ? 520 : 390;
    const height = 190;
    const svg = el("svg", {
      viewBox: `0 0 ${width} ${height}`,
      width,
      height,
      class: "schematic-svg",
      role: "img",
      "aria-label": `Esquemático de salida constante ${eq.output} = ${eq.constant}`,
    });

    const cy = 96;
    const isOne = eq.constant === "1";
    const srcColor = isOne ? "var(--svg-wire-active)" : "var(--svg-wire-inv)";

    // Constant badge
    el("rect", {
      x: 34,
      y: cy - 20,
      width: 96,
      height: 40,
      rx: 8,
      fill: "var(--svg-gate-fill)",
      stroke: srcColor,
      "stroke-width": 2,
    }, svg);
    addText(svg, 82, cy + 4, isOne ? "VCC ('1')" : "GND ('0')", {
      fill: srcColor,
      "font-family": "var(--font-mono)",
      "font-size": 12,
      "font-weight": 700,
      "text-anchor": "middle",
    });

    let wireEndX = eq.isRegistered ? 250 : 250;
    el("line", {
      x1: 130,
      y1: cy,
      x2: wireEndX,
      y2: cy,
      stroke: srcColor,
      "stroke-width": 2.2,
    }, svg);

    if (eq.isRegistered) {
      drawDffStage(svg, wireEndX, cy + 12, 86, 76, clockName);
      wireEndX += 86;
      el("line", {
        x1: wireEndX,
        y1: cy,
        x2: wireEndX + 44,
        y2: cy,
        stroke: "var(--svg-gate-dff-stroke)",
        "stroke-width": 2.2,
      }, svg);
      wireEndX += 44;
    }

    el("rect", {
      x: wireEndX,
      y: cy - 16,
      width: 112,
      height: 32,
      rx: 16,
      fill: "var(--svg-block-used-fill)",
      stroke: "var(--svg-block-used-stroke)",
      "stroke-width": 1.8,
    }, svg);
    addText(svg, wireEndX + 56, cy + 4, eq.isRegistered ? eq.baseName : eq.output, {
      fill: "var(--svg-label)",
      "font-family": "var(--font-mono)",
      "font-size": 12,
      "font-weight": 700,
      "text-anchor": "middle",
    });

    container.appendChild(svg);
    onStatus(`${eq.output} = ${eq.constant} (salida constante ${isOne ? "alta VCC" : "baja GND"})`);
    return svg;
  }

  // ------------------------------------------------------------------
  // General SOP Circuit: Input Rails -> NOT -> AND column -> OR -> [D-FF] -> Output
  // ------------------------------------------------------------------
  const varsMeta = new Map();
  eq.terms.forEach((term, tIdx) => {
    for (const lit of term.literals) {
      if (!varsMeta.has(lit.name)) {
        varsMeta.set(lit.name, {
          name: lit.name,
          needsTrue: false,
          needsInv: false,
          termIndices: new Set(),
        });
      }
      const meta = varsMeta.get(lit.name);
      if (lit.inverted) meta.needsInv = true;
      else meta.needsTrue = true;
      meta.termIndices.add(tIdx);
    }
  });

  const varsList = Array.from(varsMeta.values());
  const numTerms = eq.terms.length;
  const needsOr = numTerms > 1;
  const hasAnyAnd = eq.terms.some((t) => t.literals.length > 1);

  // Horizontal layout geometry (adaptive to label widths so pills never collide)
  const leftPad = 24;
  let railCursorX = leftPad;
  const railMap = new Map(); // name -> { trueX, invX, pillW, meta }

  for (const v of varsList) {
    const pillW = Math.max(36, Math.ceil(v.name.length * 7.6 + 16));
    const slotW = Math.max(v.needsInv ? 64 : 44, pillW + 14);
    const trueX = railCursorX + pillW / 2;
    const invX = v.needsInv ? trueX + Math.min(26, Math.max(18, pillW * 0.36)) : null;
    railMap.set(v.name, { trueX, invX, pillW, meta: v });
    railCursorX += slotW;
  }

  const busEndX = Math.max(railCursorX + 22, 160);
  const andX = busEndX + 36;
  const andW = 70;
  const andRightX = hasAnyAnd ? andX + andW : busEndX + 28;

  // Vertical layout geometry (adaptive to number of literals per term)
  const headerTopY = 54;
  const notTopY = 66;
  const gatesStartY = 114;

  const termLayouts = [];
  let cursorY = gatesStartY;
  for (let i = 0; i < numTerms; i++) {
    const lits = eq.terms[i].literals;
    const isAnd = lits.length > 1;
    const gateH = isAnd ? Math.max(38, lits.length * 14 + 12) : 26;
    const cy = cursorY + gateH / 2;
    termLayouts.push({ index: i, term: eq.terms[i], isAnd, gateH, cy });
    cursorY += gateH + 20;
  }

  const contentBottomY = Math.max(cursorY + 14, gatesStartY + 90);
  const railBottomY = contentBottomY - 12;

  const orSpanTop = termLayouts[0].cy;
  const orSpanBot = termLayouts[termLayouts.length - 1].cy;
  const orCy = (orSpanTop + orSpanBot) / 2;
  const orH = needsOr ? Math.min(Math.max(58, numTerms * 18 + 20), Math.max(76, orSpanBot - orSpanTop + 34)) : 0;
  const orW = 76;

  // Routing channel between AND outputs and OR inputs
  const routeGap = needsOr ? Math.max(52, numTerms * 12 + 24) : 24;
  const orX = andRightX + routeGap;
  const afterOrX = needsOr ? orX + orW : andRightX;

  const dffW = 90;
  const dffH = 78;
  const dffX = afterOrX + 46;
  const afterDffX = eq.isRegistered ? dffX + dffW : afterOrX;

  const outPillX = afterDffX + 36;
  const outLabel = eq.isRegistered ? eq.baseName : eq.output;
  const outPillW = Math.max(92, outLabel.length * 8.5 + 26);

  const svgWidth = Math.max(660, outPillX + outPillW + 34);
  const svgHeight = Math.max(250, contentBottomY + 28);

  const svg = el("svg", {
    viewBox: `0 0 ${svgWidth} ${svgHeight}`,
    width: svgWidth,
    height: svgHeight,
    class: "schematic-svg",
    role: "img",
    "aria-label": `Esquemático de compuertas lógicas SOP para ${eq.output}`,
  });

  // Title caption inside SVG (useful when exporting SVG)
  addText(svg, 20, 22, `Esquemático SOP · ${eq.output} (${numTerms} ${numTerms === 1 ? "término" : "términos"})`, {
    fill: "var(--svg-sublabel)",
    "font-family": "var(--font-mono)",
    "font-size": 11,
    "font-weight": 600,
  });

  const railsLayer = el("g", { class: "layer-rails" }, svg);
  const wiresLayer = el("g", { class: "layer-wires" }, svg);
  const gatesLayer = el("g", { class: "layer-gates" }, svg);

  // ------------------------------------------------------------------
  // 1. Draw Input Bus Rails + NOT gates for inverted variables
  // ------------------------------------------------------------------
  for (const [varName, r] of railMap.entries()) {
    const termsAttr = Array.from(r.meta.termIndices).join(",");
    const railGroup = el("g", {
      class: "rail-group",
      "data-path-el": "1",
      "data-var": varName,
      "data-terms": termsAttr,
    }, railsLayer);

    // Input label pill at top
    const pillW = r.pillW;
    el("rect", {
      x: r.trueX - pillW / 2,
      y: headerTopY - 22,
      width: pillW,
      height: 20,
      rx: 5,
      fill: "var(--svg-gate-fill)",
      stroke: "var(--svg-wire-true)",
      "stroke-width": 1.4,
    }, railGroup);
    addText(railGroup, r.trueX, headerTopY - 8, varName, {
      fill: "var(--svg-label)",
      "font-family": "var(--font-mono)",
      "font-size": 10,
      "font-weight": 700,
      "text-anchor": "middle",
    });

    // Main true vertical rail
    el("line", {
      x1: r.trueX,
      y1: headerTopY - 2,
      x2: r.trueX,
      y2: railBottomY,
      class: "wire-el",
      stroke: "var(--svg-wire-true)",
      "stroke-width": 1.6,
      "stroke-opacity": 0.72,
    }, railGroup);

    if (r.invX !== null) {
      // Horizontal tap from true rail into NOT gate
      el("line", {
        x1: r.trueX,
        y1: notTopY - 6,
        x2: r.invX,
        y2: notTopY - 6,
        class: "wire-el",
        stroke: "var(--svg-wire-true)",
        "stroke-width": 1.5,
      }, railGroup);
      el("circle", {
        cx: r.trueX,
        cy: notTopY - 6,
        r: 2.8,
        fill: "var(--svg-wire-true)",
      }, railGroup);
      el("line", {
        x1: r.invX,
        y1: notTopY - 6,
        x2: r.invX,
        y2: notTopY,
        class: "wire-el",
        stroke: "var(--svg-wire-true)",
        "stroke-width": 1.5,
      }, railGroup);

      drawNotGateDown(railGroup, r.invX, notTopY);

      // Inverted vertical rail
      el("line", {
        x1: r.invX,
        y1: notTopY + 21,
        x2: r.invX,
        y2: railBottomY,
        class: "wire-el",
        stroke: "var(--svg-wire-inv)",
        "stroke-width": 1.6,
        "stroke-dasharray": "5 3",
        "stroke-opacity": 0.85,
      }, railGroup);
    }
  }

  // ------------------------------------------------------------------
  // 2. Draw AND gates (per product term) + Input taps + Wires to OR/Out
  // ------------------------------------------------------------------
  const orTopPortY = orCy - (orH * 0.36);
  const orBotPortY = orCy + (orH * 0.36);

  termLayouts.forEach((tl, idx) => {
    const lits = tl.term.literals;
    const termVars = lits.map((l) => l.name).join(",");

    if (tl.isAnd) {
      const gateGroup = el("g", {
        class: "gate-group",
        "data-path-el": "1",
        "data-term-idx": idx,
        "data-vars": termVars,
        "data-expr": tl.term.raw,
      }, gatesLayer);

      drawAndGate(gateGroup, andX, tl.cy, andW, tl.gateH, `AND${idx + 1}`);

      const pinStartY = tl.cy - tl.gateH / 2 + 10;
      const pinStep = lits.length > 1 ? (tl.gateH - 20) / (lits.length - 1) : 0;

      lits.forEach((lit, lIdx) => {
        const rail = railMap.get(lit.name);
        const rx = lit.inverted ? rail.invX : rail.trueX;
        const py = pinStartY + lIdx * pinStep;
        const wireColor = lit.inverted ? "var(--svg-wire-inv)" : "var(--svg-wire-true)";

        el("line", {
          x1: rx,
          y1: py,
          x2: andX,
          y2: py,
          class: "wire-el",
          "data-path-el": "1",
          "data-term-idx": idx,
          "data-var": lit.name,
          stroke: wireColor,
          "stroke-width": 1.6,
        }, wiresLayer);

        el("circle", {
          cx: rx,
          cy: py,
          r: 3.1,
          "data-path-el": "1",
          "data-term-idx": idx,
          "data-var": lit.name,
          fill: wireColor,
        }, wiresLayer);
      });
    } else {
      // Single-literal product term: direct tap wire to OR (or output)
      const lit = lits[0];
      const rail = railMap.get(lit.name);
      const rx = lit.inverted ? rail.invX : rail.trueX;
      const wireColor = lit.inverted ? "var(--svg-wire-inv)" : "var(--svg-wire-true)";

      el("line", {
        x1: rx,
        y1: tl.cy,
        x2: andRightX,
        y2: tl.cy,
        class: "wire-el gate-group",
        "data-path-el": "1",
        "data-term-idx": idx,
        "data-var": lit.name,
        "data-vars": lit.name,
        "data-expr": tl.term.raw,
        stroke: wireColor,
        "stroke-width": 2,
      }, wiresLayer);

      el("circle", {
        cx: rx,
        cy: tl.cy,
        r: 3.3,
        "data-path-el": "1",
        "data-term-idx": idx,
        "data-var": lit.name,
        fill: wireColor,
      }, wiresLayer);
    }

    // Wire from AND output (or direct term) into OR input port
    if (needsOr) {
      const orPinY = numTerms > 1
        ? orTopPortY + (idx * (orBotPortY - orTopPortY)) / (numTerms - 1)
        : orCy;
      // Stagger bend X to avoid vertical overlap
      const bendSlot = idx < numTerms / 2 ? idx : numTerms - 1 - idx;
      const bendX = andRightX + 16 + bendSlot * Math.min(11, (routeGap - 26) / Math.max(1, Math.ceil(numTerms / 2)));
      const orEntryX = orX + 8;

      const d = `M ${andRightX} ${tl.cy} L ${bendX} ${tl.cy} L ${bendX} ${orPinY} L ${orEntryX} ${orPinY}`;
      el("path", {
        d,
        fill: "none",
        class: "wire-el",
        "data-path-el": "1",
        "data-term-idx": idx,
        "data-vars": termVars,
        stroke: "var(--svg-wire)",
        "stroke-width": 1.8,
      }, wiresLayer);
    }
  });

  // ------------------------------------------------------------------
  // 3. Draw OR Gate (if >1 product term)
  // ------------------------------------------------------------------
  const finalY = needsOr ? orCy : termLayouts[0].cy;
  if (needsOr) {
    const orGroup = el("g", {
      class: "gate-group",
      "data-path-el": "1",
      "data-role": "or-gate",
    }, gatesLayer);
    drawOrGate(orGroup, orX, orCy, orW, orH);
  }

  // ------------------------------------------------------------------
  // 4. Optional D Flip-Flop Stage (for `.d` sequential equations)
  // ------------------------------------------------------------------
  if (eq.isRegistered) {
    el("line", {
      x1: afterOrX,
      y1: finalY,
      x2: dffX,
      y2: finalY,
      class: "wire-el",
      "data-path-el": "1",
      "data-role": "out-wire",
      stroke: "var(--svg-gate-or-stroke)",
      "stroke-width": 2.1,
    }, wiresLayer);

    const dffGroup = el("g", {
      class: "gate-group",
      "data-path-el": "1",
      "data-role": "dff-gate",
    }, gatesLayer);
    drawDffStage(dffGroup, dffX, finalY + 12, dffW, dffH, clockName);

    el("line", {
      x1: afterDffX,
      y1: finalY,
      x2: outPillX,
      y2: finalY,
      class: "wire-el",
      "data-path-el": "1",
      "data-role": "out-wire",
      stroke: "var(--svg-gate-dff-stroke)",
      "stroke-width": 2.2,
    }, wiresLayer);
  } else {
    el("line", {
      x1: afterOrX,
      y1: finalY,
      x2: outPillX,
      y2: finalY,
      class: "wire-el",
      "data-path-el": "1",
      "data-role": "out-wire",
      stroke: "var(--svg-gate-or-stroke)",
      "stroke-width": 2.2,
    }, wiresLayer);
  }

  // ------------------------------------------------------------------
  // 5. Final Output Terminal Pill
  // ------------------------------------------------------------------
  const outGroup = el("g", {
    "data-path-el": "1",
    "data-role": "output-pill",
  }, gatesLayer);
  el("rect", {
    x: outPillX,
    y: finalY - 16,
    width: outPillW,
    height: 32,
    rx: 16,
    fill: eq.isRegistered ? "var(--violet-bg)" : "var(--svg-block-used-fill)",
    stroke: eq.isRegistered ? "var(--svg-gate-dff-stroke)" : "var(--svg-block-used-stroke)",
    "stroke-width": 2,
  }, outGroup);
  addText(outGroup, outPillX + outPillW / 2, finalY + 4, outLabel, {
    fill: "var(--svg-label)",
    "font-family": "var(--font-mono)",
    "font-size": 12,
    "font-weight": 700,
    "text-anchor": "middle",
  });

  // ------------------------------------------------------------------
  // 6. Interactive Hover Highlighting
  // ------------------------------------------------------------------
  const defaultStatus = `Salida ${eq.output}: ${varsList.length} entrada(s) · ${numTerms} término(s) producto${eq.isRegistered ? ` · Registro D-FF (${clockName})` : " · Combinacional"} — Pasa el cursor sobre una compuerta o riel para resaltar la ruta.`;
  onStatus(defaultStatus);

  const allPathEls = svg.querySelectorAll("[data-path-el]");

  function clearHighlight() {
    svg.classList.remove("has-hover");
    allPathEls.forEach((n) => n.classList.remove("is-highlighted"));
    onStatus(defaultStatus);
  }

  function highlightTerm(termIdx) {
    svg.classList.add("has-hover");
    const term = eq.terms[termIdx];
    const usedVars = new Set(term.literals.map((l) => l.name));

    allPathEls.forEach((n) => {
      const tAttr = n.getAttribute("data-term-idx");
      const role = n.getAttribute("data-role");
      const varAttr = n.getAttribute("data-var");
      const isRail = n.classList.contains("rail-group");

      const match =
        (tAttr !== null && Number(tAttr) === termIdx) ||
        (isRail && usedVars.has(varAttr)) ||
        role === "or-gate" ||
        role === "dff-gate" ||
        role === "out-wire" ||
        role === "output-pill";

      n.classList.toggle("is-highlighted", match);
    });

    onStatus(`PT${termIdx + 1} / ${numTerms}: ${term.raw}  →  ${eq.output}`);
  }

  function highlightVar(varName) {
    svg.classList.add("has-hover");
    const meta = varsMeta.get(varName);
    const matchingTerms = meta ? meta.termIndices : new Set();

    allPathEls.forEach((n) => {
      const tAttr = n.getAttribute("data-term-idx");
      const varAttr = n.getAttribute("data-var");
      const role = n.getAttribute("data-role");
      const isRail = n.classList.contains("rail-group");

      const match =
        (isRail && varAttr === varName) ||
        (varAttr === varName) ||
        (tAttr !== null && matchingTerms.has(Number(tAttr)) && n.classList.contains("gate-group")) ||
        (tAttr !== null && matchingTerms.has(Number(tAttr)) && n.tagName === "path" && !varAttr) ||
        role === "or-gate" ||
        role === "dff-gate" ||
        role === "out-wire" ||
        role === "output-pill";

      n.classList.toggle("is-highlighted", match);
    });

    const ptList = Array.from(matchingTerms).map((i) => `PT${i + 1}`).join(", ");
    onStatus(`Entrada '${varName}' alimenta ${matchingTerms.size} término(s): ${ptList}`);
  }

  svg.querySelectorAll("[data-term-idx]").forEach((node) => {
    const idx = Number(node.getAttribute("data-term-idx"));
    node.addEventListener("mouseenter", () => highlightTerm(idx));
    node.addEventListener("mouseleave", clearHighlight);
  });

  svg.querySelectorAll(".rail-group").forEach((node) => {
    const varName = node.getAttribute("data-var");
    node.addEventListener("mouseenter", () => highlightVar(varName));
    node.addEventListener("mouseleave", clearHighlight);
  });

  svg.querySelectorAll('[data-role="or-gate"], [data-role="dff-gate"]').forEach((node) => {
    node.addEventListener("mouseenter", () => {
      svg.classList.add("has-hover");
      allPathEls.forEach((n) => n.classList.add("is-highlighted"));
      onStatus(`Ecuación completa: ${eq.rawLine}`);
    });
    node.addEventListener("mouseleave", clearHighlight);
  });

  container.appendChild(svg);
  return svg;
}

/**
 * Exports an in-page SVG element with resolved theme CSS custom properties inlined
 * so the downloaded .svg renders faithfully outside the web app.
 */
export function downloadThemedSvg(svgEl, filename) {
  if (!svgEl) return;
  const clone = svgEl.cloneNode(true);
  clone.setAttribute("xmlns", SVG_NS);

  const computed = getComputedStyle(document.documentElement);
  const varNames = [
    "--font-sans", "--font-mono",
    "--svg-bg", "--svg-wire", "--svg-wire-true", "--svg-wire-inv", "--svg-wire-active",
    "--svg-gate-fill", "--svg-gate-stroke", "--svg-gate-or-stroke", "--svg-gate-dff-stroke", "--svg-gate-text",
    "--svg-chip-fill", "--svg-chip-stroke",
    "--svg-block-idle-fill", "--svg-block-idle-stroke",
    "--svg-block-used-fill", "--svg-block-used-stroke",
    "--svg-block-clk-fill", "--svg-block-clk-stroke",
    "--svg-block-pim-fill", "--svg-block-pim-stroke",
    "--svg-block-err-fill", "--svg-block-err-stroke",
    "--svg-label", "--svg-sublabel", "--violet-bg",
  ];
  const cssVars = varNames
    .map((v) => `${v}: ${computed.getPropertyValue(v).trim()};`)
    .join(" ");

  const styleEl = el("style", {});
  styleEl.textContent = `:root { ${cssVars} } svg { background: var(--svg-bg); }`;
  clone.insertBefore(styleEl, clone.firstChild);

  const serializer = new XMLSerializer();
  const source = serializer.serializeToString(clone);
  const blob = new Blob([source], { type: "image/svg+xml;charset=utf-8" });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  URL.revokeObjectURL(url);
}
