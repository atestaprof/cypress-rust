/**
 * WarpPLD Studio — Didactic Pure-SVG PLD / CPLD Architecture Block Diagrams
 * Accurate architectural views for GAL16V8, GAL22V10, and Cypress CY37032VP44
 * derived directly from `src/device.rs`, with live design resource overlays.
 */

const SVG_NS = "http://www.w3.org/2000/svg";

function el(tag, attrs = {}, parent = null) {
  const node = document.createElementNS(SVG_NS, tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (v !== undefined && v !== null) node.setAttribute(k, String(v));
  }
  if (parent) parent.appendChild(node);
  return node;
}

function addText(parent, x, y, text, attrs = {}) {
  const t = el("text", { x, y, ...attrs }, parent);
  t.textContent = text;
  return t;
}

function truncate(str, maxLen) {
  const s = String(str ?? "");
  return s.length > maxLen ? `${s.slice(0, maxLen - 1)}…` : s;
}

const CHIP_SPECS = {
  GAL16V8: {
    title: "Lattice GAL16V8 (DIP-20 · 2,194 fusibles)",
    maxInputs: 16,
    maxOutputs: 8,
    olmcPins: [19, 18, 17, 16, 15, 14, 13, 12],
    olmcPts: [8, 8, 8, 8, 8, 8, 8, 8],
  },
  GAL22V10: {
    title: "Lattice GAL22V10 (DIP-24 · 5,828 fusibles)",
    maxInputs: 22,
    maxOutputs: 10,
    olmcPins: [23, 22, 21, 20, 19, 18, 17, 16, 15, 14],
    olmcPts: [8, 10, 12, 14, 16, 16, 14, 12, 10, 8],
  },
  CY37032: {
    title: "Cypress Ultra37000 CY37032VP44 (PLCC-44 · 15,034 fusibles)",
    maxInputs: 37,
    maxOutputs: 32,
    lab1Pins: [2, 3, 4, 5, 6, 7, 8, 9, 14, 15, 16, 17, 18, 19, 20, 21],
    lab2Pins: [24, 25, 26, 27, 28, 29, 30, 31, 36, 37, 38, 39, 40, 41, 42, 43],
    dedicatedClkPins: [10, 13, 32, 35],
    dedicatedInOnlyPin: 33,
  },
};

function buildUsageContext(device, plan, planError, plaStats) {
  const spec = CHIP_SPECS[device] ?? CHIP_SPECS.GAL22V10;
  const outputByPin = new Map();
  const inputByPin = new Map();

  if (plan) {
    for (const out of plan.outputs || []) {
      outputByPin.set(out.pin, {
        ...out,
        ptsUsed: plaStats?.ptsByOutput?.[out.signal] ?? 0,
      });
    }
    for (const inp of plan.inputs || []) {
      inputByPin.set(inp.pin, inp);
    }
  }

  const inputsUsed = plan ? (plan.inputs?.length ?? 0) : (plaStats?.nin ?? 0);
  const outputsUsed = plan ? (plan.outputs?.length ?? 0) : (plaStats?.nout ?? 0);
  const mode = plan ? plan.mode : planError ? "Sobrecapacidad / Error" : "Sin plan";
  const hasClock = Boolean(plan?.clock);
  const hasOe = Boolean(plan?.oe);

  let maxPtUsed = 0;
  let totalPtsUsed = 0;
  if (plaStats?.ptsByOutput) {
    for (const count of Object.values(plaStats.ptsByOutput)) {
      totalPtsUsed += count;
      if (count > maxPtUsed) maxPtUsed = count;
    }
  }

  return {
    spec,
    device,
    plan,
    planError,
    outputByPin,
    inputByPin,
    inputsUsed,
    outputsUsed,
    mode,
    hasClock,
    hasOe,
    maxPtUsed,
    totalPtsUsed,
    uniqueCubes: plaStats?.cubeCount ?? 0,
  };
}

/**
 * Renders the capacity meters bar grid above the PLD block diagram.
 */
export function renderPldCapacityMeters(container, device, plan, planError, plaStats) {
  const ctx = buildUsageContext(device, plan, planError, plaStats);
  const { spec } = ctx;

  const inPct = Math.min(100, Math.round((ctx.inputsUsed / spec.maxInputs) * 100));
  const outPct = Math.min(100, Math.round((ctx.outputsUsed / spec.maxOutputs) * 100));
  const inOver = ctx.inputsUsed > spec.maxInputs;
  const outOver = ctx.outputsUsed > spec.maxOutputs;

  const cards = [
    {
      label: "Entradas Lógicas",
      value: `${ctx.inputsUsed} / ${spec.maxInputs}`,
      pct: inPct,
      tone: inOver ? "danger" : inPct > 80 ? "warn" : "info",
      sub: inOver
        ? "Excede entradas del dispositivo"
        : `${spec.maxInputs - ctx.inputsUsed} disponibles en matriz AND`,
    },
    {
      label: device === "CY37032" ? "Macroceldas (LAB1 + LAB2)" : "Macroceldas / OLMCs",
      value: `${ctx.outputsUsed} / ${spec.maxOutputs}`,
      pct: outPct,
      tone: outOver ? "danger" : outPct > 80 ? "warn" : "",
      sub:
        device === "CY37032" && plan
          ? (() => {
              const l1 = (plan.outputs || []).filter((o) => spec.lab1Pins.includes(o.pin)).length;
              const l2 = (plan.outputs || []).filter((o) => spec.lab2Pins.includes(o.pin)).length;
              return `LAB1: ${l1}/16 · LAB2: ${l2}/16`;
            })()
          : outOver
          ? "Excede OLMCs físicas del chip"
          : `${spec.maxOutputs - ctx.outputsUsed} macroceldas libres`,
    },
    {
      label: "Términos Producto (PTs)",
      value: `${ctx.uniqueCubes} cubos · máx ${ctx.maxPtUsed} PT/sal`,
      pct: Math.min(100, Math.round((ctx.maxPtUsed / (device === "GAL22V10" ? 16 : device === "GAL16V8" ? 8 : 16)) * 100)),
      tone: planError ? "danger" : "info",
      sub:
        device === "GAL22V10"
          ? "Capacidad asimétrica: 8..16 PTs por OLMC"
          : device === "GAL16V8"
          ? "7/8 PTs por OLMC · 64 PTs totales"
          : "5 PTs ded/MC · 80 PTs por LAB (steering)",
    },
    {
      label: "Modo y Control Global",
      value: ctx.mode,
      pct: ctx.hasClock ? 100 : 40,
      tone: planError ? "danger" : ctx.hasClock ? "warn" : "",
      sub: ctx.hasClock
        ? `CLK activo: ${plan.clock.signal} (Pin ${plan.clock.pin})${ctx.hasOe ? ` · /OE Pin ${plan.oe.pin}` : ""}`
        : "Diseño combinacional puro (sin reloj)",
    },
  ];

  container.innerHTML = cards
    .map(
      (c) => `
      <div class="capacity-card">
        <div class="capacity-card-head">
          <span class="capacity-label">${c.label}</span>
          <span class="capacity-value">${c.value}</span>
        </div>
        <div class="capacity-track">
          <div class="capacity-fill ${c.tone}" style="width: ${c.pct}%"></div>
        </div>
        <div class="capacity-sub">${c.sub}</div>
      </div>`
    )
    .join("");
}

/**
 * Renders the GAL16V8 or GAL22V10 architectural block diagram SVG.
 */
function renderGalDiagram(ctx, onStatus) {
  const is16 = ctx.device === "GAL16V8";
  const width = 940;
  const height = is16 ? 464 : 542;
  const svg = el("svg", {
    viewBox: `0 0 ${width} ${height}`,
    width,
    height,
    class: "pld-svg",
    role: "img",
    "aria-label": `Diagrama de bloques de ${ctx.spec.title}`,
  });

  // Outer IC package frame
  el("rect", {
    x: 16,
    y: 16,
    width: width - 32,
    height: height - 32,
    rx: 14,
    fill: "var(--svg-chip-fill)",
    stroke: ctx.planError ? "var(--svg-block-err-stroke)" : "var(--svg-chip-stroke)",
    "stroke-width": 2,
  }, svg);

  addText(svg, 34, 42, ctx.spec.title, {
    fill: "var(--svg-label)",
    "font-family": "var(--font-mono)",
    "font-size": 13,
    "font-weight": 700,
  });

  addText(svg, width - 34, 42, `Modo: ${ctx.mode} · Ent: ${ctx.inputsUsed}/${ctx.spec.maxInputs} · OLMCs: ${ctx.outputsUsed}/${ctx.spec.maxOutputs}`, {
    fill: ctx.planError ? "var(--svg-block-err-stroke)" : "var(--svg-sublabel)",
    "font-family": "var(--font-mono)",
    "font-size": 11,
    "font-weight": 600,
    "text-anchor": "end",
  });

  // 1. Left column: Global Clock / OE + Dedicated Input Pins
  const leftX = 36;
  const leftW = 190;

  // Clock block
  const clkY = 74;
  const clkH = is16 ? 58 : 54;
  const clkGroup = el("g", { class: "pld-cell" }, svg);
  el("rect", {
    x: leftX,
    y: clkY,
    width: leftW,
    height: clkH,
    rx: 8,
    fill: ctx.hasClock ? "var(--svg-block-clk-fill)" : "var(--svg-block-idle-fill)",
    stroke: ctx.hasClock ? "var(--svg-block-clk-stroke)" : "var(--svg-block-idle-stroke)",
    "stroke-width": 1.8,
  }, clkGroup);
  addText(clkGroup, leftX + 12, clkY + 21, is16 ? "Pin 1 · CLK / IN" : "Pin 1 · CLK / IN0", {
    fill: "var(--svg-label)",
    "font-family": "var(--font-mono)",
    "font-size": 11,
    "font-weight": 700,
  });
  addText(
    clkGroup,
    leftX + 12,
    clkY + 39,
    ctx.hasClock
      ? `⚡ Activo: ${truncate(ctx.plan.clock.signal, 16)}`
      : ctx.inputByPin.has(1)
      ? `Entrada: ${truncate(ctx.inputByPin.get(1).signal, 16)}`
      : "Red global reloj (sin uso)",
    {
      fill: ctx.hasClock ? "var(--svg-block-clk-stroke)" : "var(--svg-sublabel)",
      "font-family": "var(--font-mono)",
      "font-size": 10,
    }
  );
  clkGroup.addEventListener("mouseenter", () => {
    onStatus(
      ctx.hasClock
        ? `Pin 1 (CLK Global): alimenta los Flip-Flops D de todas las OLMCs registradas con '${ctx.plan.clock.signal}'.`
        : "Pin 1: Entrada dedicada o reloj global (CLK) cuando el diseño es secuencial."
    );
  });

  // Dedicated inputs box
  const inBoxY = clkY + clkH + 14;
  const inBoxH = is16 ? 186 : 244;
  const dedicatedPins = is16 ? [2, 3, 4, 5, 6, 7, 8, 9] : [2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13];
  const usedDedCount = dedicatedPins.filter((p) => ctx.inputByPin.has(p)).length;

  const inGroup = el("g", { class: "pld-cell" }, svg);
  el("rect", {
    x: leftX,
    y: inBoxY,
    width: leftW,
    height: inBoxH,
    rx: 8,
    fill: usedDedCount > 0 ? "var(--svg-block-pim-fill)" : "var(--svg-block-idle-fill)",
    stroke: usedDedCount > 0 ? "var(--svg-block-pim-stroke)" : "var(--svg-block-idle-stroke)",
    "stroke-width": 1.8,
  }, inGroup);
  addText(inGroup, leftX + 12, inBoxY + 21, is16 ? "Entradas Ded. (P2–P9)" : "Entradas Ded. (P2–11,13)", {
    fill: "var(--svg-label)",
    "font-family": "var(--font-mono)",
    "font-size": 10.5,
    "font-weight": 700,
  });
  addText(inGroup, leftX + 12, inBoxY + 37, `Ocupadas: ${usedDedCount} / ${dedicatedPins.length}`, {
    fill: "var(--svg-sublabel)",
    "font-family": "var(--font-mono)",
    "font-size": 9.8,
  });

  // Mini pin badges inside dedicated inputs box
  dedicatedPins.forEach((pin, idx) => {
    const col = idx % 2;
    const row = Math.floor(idx / 2);
    const px = leftX + 10 + col * 86;
    const py = inBoxY + 48 + row * 28;
    const assigned = ctx.inputByPin.get(pin);
    el("rect", {
      x: px,
      y: py,
      width: 80,
      height: 22,
      rx: 4,
      fill: assigned ? "var(--svg-block-used-fill)" : "var(--svg-chip-fill)",
      stroke: assigned ? "var(--svg-block-used-stroke)" : "var(--svg-block-idle-stroke)",
      "stroke-width": 1.2,
    }, inGroup);
    addText(inGroup, px + 6, py + 14.5, assigned ? `P${pin}:${truncate(assigned.signal, 6)}` : `P${pin} libre`, {
      fill: assigned ? "var(--svg-label)" : "var(--svg-sublabel)",
      "font-family": "var(--font-mono)",
      "font-size": 9.2,
      "font-weight": assigned ? 700 : 500,
    });
  });

  inGroup.addEventListener("mouseenter", () => {
    const list = dedicatedPins
      .filter((p) => ctx.inputByPin.has(p))
      .map((p) => `Pin ${p}=${ctx.inputByPin.get(p).signal}`)
      .join(", ");
    onStatus(
      list
        ? `Entradas dedicadas activas (${usedDedCount}/${dedicatedPins.length}): ${list}`
        : `Banco de entradas dedicadas (${dedicatedPins.length} pines): buffers verdadero/complemento hacia la matriz AND.`
    );
  });

  // Bottom-left block: Pin 11 (/OE) for GAL16V8 or AR/SP Global Control for GAL22V10
  const botY = inBoxY + inBoxH + 14;
  const botH = 54;
  const botGroup = el("g", { class: "pld-cell" }, svg);
  const botActive = is16 ? ctx.hasOe || ctx.inputByPin.has(11) : ctx.hasClock;
  el("rect", {
    x: leftX,
    y: botY,
    width: leftW,
    height: botH,
    rx: 8,
    fill: botActive ? "var(--svg-block-clk-fill)" : "var(--svg-block-idle-fill)",
    stroke: botActive ? "var(--svg-block-clk-stroke)" : "var(--svg-block-idle-stroke)",
    "stroke-width": 1.6,
  }, botGroup);
  addText(botGroup, leftX + 12, botY + 21, is16 ? "Pin 11 · /OE / IN" : "Filas Globales AR / SP", {
    fill: "var(--svg-label)",
    "font-family": "var(--font-mono)",
    "font-size": 10.5,
    "font-weight": 700,
  });
  addText(
    botGroup,
    leftX + 12,
    botY + 39,
    is16
      ? ctx.hasOe
        ? `⚡ /OE: ${truncate(ctx.plan.oe.signal, 16)}`
        : ctx.inputByPin.has(11)
        ? `Entrada: ${truncate(ctx.inputByPin.get(11).signal, 16)}`
        : "Tri-state / Entrada libre"
      : "AR (L0000) · SP (L5764)",
    {
      fill: "var(--svg-sublabel)",
      "font-family": "var(--font-mono)",
      "font-size": 9.3,
    }
  );
  botGroup.addEventListener("mouseenter", () => {
    onStatus(
      is16
        ? "Pin 11 en GAL16V8: entrada general en modo Simple/Complex, o habilitación /OE dedicada en modo Registered."
        : "GAL22V10 incluye 1 término producto global de Reset Asíncrono (AR) y 1 de Preset Síncrono (SP) conectados a todas las OLMCs."
    );
  });

  // 2. Center block: Programmable AND Array Matrix
  const andX = 266;
  const andY = 74;
  const andW = 248;
  const andH = height - 156;
  const andGroup = el("g", { class: "pld-cell" }, svg);
  el("rect", {
    x: andX,
    y: andY,
    width: andW,
    height: andH,
    rx: 10,
    fill: ctx.planError ? "var(--svg-block-err-fill)" : "var(--svg-block-pim-fill)",
    stroke: ctx.planError ? "var(--svg-block-err-stroke)" : "var(--svg-block-pim-stroke)",
    "stroke-width": 2,
  }, andGroup);

  addText(andGroup, andX + andW / 2, andY + 24, "MATRIZ AND PROGRAMABLE", {
    fill: "var(--svg-label)",
    "font-family": "var(--font-mono)",
    "font-size": 11.5,
    "font-weight": 700,
    "text-anchor": "middle",
  });
  addText(
    andGroup,
    andX + andW / 2,
    andY + 42,
    is16 ? "32 cols (16 × 2) × 64 PTs" : "44 cols (22 × 2) × 132 filas",
    {
      fill: "var(--svg-sublabel)",
      "font-family": "var(--font-mono)",
      "font-size": 10,
      "text-anchor": "middle",
    }
  );

  // Decorative fuse grid inside AND array
  const gridLeft = andX + 22;
  const gridTop = andY + 58;
  const gridW = andW - 44;
  const gridH = andH - 96;
  const vCols = is16 ? 10 : 12;
  const hRows = is16 ? 8 : 10;

  for (let c = 0; c < vCols; c++) {
    const gx = gridLeft + (c * gridW) / (vCols - 1);
    el("line", {
      x1: gx,
      y1: gridTop,
      x2: gx,
      y2: gridTop + gridH,
      stroke: "var(--svg-wire-true)",
      "stroke-width": 1,
      "stroke-opacity": 0.35,
    }, andGroup);
  }
  for (let r = 0; r < hRows; r++) {
    const gy = gridTop + (r * gridH) / (hRows - 1);
    const pin = ctx.spec.olmcPins[r];
    const used = ctx.outputByPin.has(pin);
    el("line", {
      x1: gridLeft,
      y1: gy,
      x2: gridLeft + gridW,
      y2: gy,
      stroke: used ? "var(--svg-block-used-stroke)" : "var(--svg-wire)",
      "stroke-width": used ? 1.8 : 1,
      "stroke-opacity": used ? 0.85 : 0.32,
    }, andGroup);
    if (used) {
      // Programmed fuse dots representation
      for (let d = 1; d <= 3; d++) {
        const dx = gridLeft + (((r * 3 + d * 2) % vCols) * gridW) / (vCols - 1);
        el("circle", { cx: dx, cy: gy, r: 2.6, fill: "var(--svg-block-used-stroke)" }, andGroup);
      }
    }
  }

  addText(andGroup, andX + andW / 2, andY + andH - 14, `Cubos activos: ${ctx.uniqueCubes} · Entradas: ${ctx.inputsUsed}/${ctx.spec.maxInputs}`, {
    fill: "var(--svg-label)",
    "font-family": "var(--font-mono)",
    "font-size": 10,
    "font-weight": 600,
    "text-anchor": "middle",
  });
  andGroup.addEventListener("mouseenter", () => {
    onStatus(
      `Matriz AND ${ctx.device}: ${ctx.inputsUsed}/${ctx.spec.maxInputs} entradas activas, ${ctx.uniqueCubes} cubos minimizados por Espresso.`
    );
  });

  // Bus arrows: Left -> AND array
  el("line", {
    x1: leftX + leftW,
    y1: inBoxY + inBoxH / 2,
    x2: andX,
    y2: inBoxY + inBoxH / 2,
    stroke: "var(--svg-wire-true)",
    "stroke-width": 2.4,
  }, svg);

  // Clock wire routed cleanly ABOVE AND array (never crosses title text)
  const olmcX = 560;
  const olmcW = 342;
  const olmcCount = ctx.spec.olmcPins.length;
  const olmcAreaTop = 74;
  const olmcRowH = is16 ? 35 : 34;
  const olmcGap = 6;
  const olmcBottomY = olmcAreaTop + olmcCount * (olmcRowH + olmcGap) - olmcGap;

  if (ctx.hasClock) {
    const clkRouteTopY = 58;
    const clkBusX = andX + andW + 22;
    el("path", {
      d: `M ${leftX + leftW / 2} ${clkY} L ${leftX + leftW / 2} ${clkRouteTopY} L ${clkBusX} ${clkRouteTopY} L ${clkBusX} ${olmcBottomY - 12} L ${olmcX} ${olmcBottomY - 12}`,
      fill: "none",
      stroke: "var(--svg-block-clk-stroke)",
      "stroke-width": 1.8,
      "stroke-dasharray": "5 3",
    }, svg);
  }

  // 3. Right column: OLMCs (Macrocells + Fixed OR + XOR/D-FF + I/O Pin)

  ctx.spec.olmcPins.forEach((pin, idx) => {
    const ry = olmcAreaTop + idx * (olmcRowH + olmcGap);
    const maxPts = ctx.spec.olmcPts[idx];
    const outInfo = ctx.outputByPin.get(pin);
    const inInfo = ctx.inputByPin.get(pin);
    const isOut = Boolean(outInfo);
    const isInOnly = !isOut && Boolean(inInfo);
    const ptOver = isOut && outInfo.ptsUsed > maxPts;

    // Connecting line from AND array to OLMC
    el("line", {
      x1: andX + andW,
      y1: ry + olmcRowH / 2,
      x2: olmcX,
      y2: ry + olmcRowH / 2,
      stroke: isOut
        ? ptOver
          ? "var(--svg-block-err-stroke)"
          : "var(--svg-block-used-stroke)"
        : "var(--svg-wire)",
      "stroke-width": isOut ? 2 : 1.1,
      "stroke-opacity": isOut ? 0.95 : 0.45,
    }, svg);

    const cell = el("g", { class: "pld-cell" }, svg);
    el("rect", {
      x: olmcX,
      y: ry,
      width: olmcW,
      height: olmcRowH,
      rx: 7,
      fill: ptOver
        ? "var(--svg-block-err-fill)"
        : isOut
        ? "var(--svg-block-used-fill)"
        : isInOnly
        ? "var(--svg-block-pim-fill)"
        : "var(--svg-block-idle-fill)",
      stroke: ptOver
        ? "var(--svg-block-err-stroke)"
        : isOut
        ? "var(--svg-block-used-stroke)"
        : isInOnly
        ? "var(--svg-block-pim-stroke)"
        : "var(--svg-block-idle-stroke)",
      "stroke-width": isOut || isInOnly ? 1.7 : 1.1,
    }, cell);

    // OLMC ID & Pin
    addText(cell, olmcX + 10, ry + 14.5, `OLMC${idx} · Pin ${pin}`, {
      fill: "var(--svg-label)",
      "font-family": "var(--font-mono)",
      "font-size": 10.2,
      "font-weight": 700,
    });

    // Signal label or idle
    const sigText = isOut
      ? `${truncate(outInfo.signal, 15)} ${outInfo.registered ? "[D-FF]" : "[COMB]"}`
      : isInOnly
      ? `IN: ${truncate(inInfo.signal, 16)}`
      : "Disponible (I/O)";
    addText(cell, olmcX + 10, ry + 28, sigText, {
      fill: isOut ? "var(--svg-block-used-stroke)" : isInOnly ? "var(--svg-block-pim-stroke)" : "var(--svg-sublabel)",
      "font-family": "var(--font-mono)",
      "font-size": 9.6,
      "font-weight": isOut || isInOnly ? 700 : 500,
    });

    // PT Capacity Bar inside each OLMC (great visual for GAL22V10 asymmetric PTs!)
    const barMaxW = 104;
    const barW = Math.round((maxPts / 16) * barMaxW);
    const barX = olmcX + olmcW - barMaxW - 14;
    const barY = ry + 18;
    el("rect", {
      x: barX,
      y: barY,
      width: barW,
      height: 8,
      rx: 4,
      fill: "var(--svg-chip-fill)",
      stroke: "var(--svg-block-idle-stroke)",
      "stroke-width": 1,
    }, cell);

    if (isOut && outInfo.ptsUsed > 0) {
      const fillW = Math.min(barW, Math.round((outInfo.ptsUsed / maxPts) * barW));
      el("rect", {
        x: barX,
        y: barY,
        width: Math.max(4, fillW),
        height: 8,
        rx: 4,
        fill: ptOver ? "var(--svg-block-err-stroke)" : "var(--svg-block-used-stroke)",
      }, cell);
    }

    addText(cell, barX, ry + 13.5, isOut ? `${outInfo.ptsUsed}/${maxPts} PTs` : `${maxPts} PTs máx`, {
      fill: ptOver ? "var(--svg-block-err-stroke)" : "var(--svg-sublabel)",
      "font-family": "var(--font-mono)",
      "font-size": 9.2,
      "font-weight": 600,
    });

    cell.addEventListener("mouseenter", () => {
      if (isOut) {
        onStatus(
          `OLMC${idx} (Pin ${pin}): salida '${outInfo.signal}' · ${outInfo.registered ? "Registrada D-FF + retroalimentación Q̄" : "Combinacional"} · ${outInfo.ptsUsed}/${maxPts} PTs · ${outInfo.locked ? "Bloqueado" : "Auto"}`
        );
      } else if (isInOnly) {
        onStatus(`OLMC${idx} (Pin ${pin}): usada como entrada I/O para '${inInfo.signal}' (tri-state deshabilitado).`);
      } else {
        onStatus(`OLMC${idx} (Pin ${pin}): macrocelda libre con capacidad de ${maxPts} términos producto (OR fijo + XOR + D-FF).`);
      }
    });
  });

  // Feedback loop arrow from OLMCs back to AND array with clean bottom clearance
  const fbY = height - 48;
  el("path", {
    d: `M ${olmcX + 64} ${olmcBottomY} L ${olmcX + 64} ${fbY} L ${andX + andW / 2} ${fbY} L ${andX + andW / 2} ${andY + andH}`,
    fill: "none",
    stroke: "var(--svg-gate-dff-stroke)",
    "stroke-width": 1.6,
    "stroke-dasharray": "5 3",
  }, svg);
  addText(svg, (andX + andW / 2 + olmcX + 64) / 2, fbY + 16, "Retroalimentación interna I/O y Q̄ (FB) → Matriz AND", {
    fill: "var(--svg-gate-dff-stroke)",
    "font-family": "var(--font-mono)",
    "font-size": 9.8,
    "font-weight": 600,
    "text-anchor": "middle",
  });

  return svg;
}

/**
 * Renders the Cypress Ultra37000 CY37032VP44 CPLD architectural block diagram SVG.
 */
function renderCy37032Diagram(ctx, onStatus) {
  const width = 940;
  const height = 510;
  const svg = el("svg", {
    viewBox: `0 0 ${width} ${height}`,
    width,
    height,
    class: "pld-svg",
    role: "img",
    "aria-label": `Diagrama de bloques de ${ctx.spec.title}`,
  });

  el("rect", {
    x: 16,
    y: 16,
    width: width - 32,
    height: height - 32,
    rx: 14,
    fill: "var(--svg-chip-fill)",
    stroke: ctx.planError ? "var(--svg-block-err-stroke)" : "var(--svg-chip-stroke)",
    "stroke-width": 2,
  }, svg);

  addText(svg, 34, 42, ctx.spec.title, {
    fill: "var(--svg-label)",
    "font-family": "var(--font-mono)",
    "font-size": 13,
    "font-weight": 700,
  });

  addText(svg, width - 34, 42, `Modo: ${ctx.mode} · Ent: ${ctx.inputsUsed}/37 · MCs: ${ctx.outputsUsed}/32`, {
    fill: ctx.planError ? "var(--svg-block-err-stroke)" : "var(--svg-sublabel)",
    "font-family": "var(--font-mono)",
    "font-size": 11,
    "font-weight": 600,
    "text-anchor": "end",
  });

  // Top Global Clocks & Dedicated Input Bar
  const topY = 58;
  const topPins = [
    { pin: 10, label: "P10 CLK0/IN" },
    { pin: 13, label: "P13 CLK1/IN" },
    { pin: 32, label: "P32 CLK2/IN" },
    { pin: 35, label: "P35 CLK3/IN" },
    { pin: 33, label: "P33 IN36 (solo IN)" },
  ];

  topPins.forEach((tp, i) => {
    const bw = 166;
    const bx = 34 + i * 176;
    const isClkActive = ctx.plan?.clock?.pin === tp.pin;
    const inInfo = ctx.inputByPin.get(tp.pin);
    const cell = el("g", { class: "pld-cell" }, svg);
    el("rect", {
      x: bx,
      y: topY,
      width: bw,
      height: 46,
      rx: 8,
      fill: isClkActive
        ? "var(--svg-block-clk-fill)"
        : inInfo
        ? "var(--svg-block-pim-fill)"
        : "var(--svg-block-idle-fill)",
      stroke: isClkActive
        ? "var(--svg-block-clk-stroke)"
        : inInfo
        ? "var(--svg-block-pim-stroke)"
        : "var(--svg-block-idle-stroke)",
      "stroke-width": isClkActive || inInfo ? 1.8 : 1.2,
    }, cell);
    addText(cell, bx + 10, topY + 18, tp.label, {
      fill: "var(--svg-label)",
      "font-family": "var(--font-mono)",
      "font-size": 10,
      "font-weight": 700,
    });
    addText(
      cell,
      bx + 10,
      topY + 35,
      isClkActive
        ? `⚡ CLK: ${truncate(ctx.plan.clock.signal, 13)}`
        : inInfo
        ? `IN: ${truncate(inInfo.signal, 14)}`
        : "Disponible",
      {
        fill: isClkActive ? "var(--svg-block-clk-stroke)" : "var(--svg-sublabel)",
        "font-family": "var(--font-mono)",
        "font-size": 9.5,
      }
    );
    cell.addEventListener("mouseenter", () => {
      onStatus(
        isClkActive
          ? `Pin ${tp.pin}: reloj global activo '${ctx.plan.clock.signal}' conectado a LAB1 y LAB2.`
          : inInfo
          ? `Pin ${tp.pin}: entrada dedicada '${inInfo.signal}' hacia la Matriz PIM.`
          : `Pin ${tp.pin} (${tp.label}): entrada dedicada de baja latencia al PIM.`
      );
    });
  });

  // Central PIM (Programmable Interconnect Matrix)
  const pimX = 368;
  const pimY = 128;
  const pimW = 204;
  const pimH = 338;
  const pimGroup = el("g", { class: "pld-cell" }, svg);
  el("rect", {
    x: pimX,
    y: pimY,
    width: pimW,
    height: pimH,
    rx: 12,
    fill: "var(--svg-block-pim-fill)",
    stroke: "var(--svg-block-pim-stroke)",
    "stroke-width": 2,
  }, pimGroup);
  addText(pimGroup, pimX + pimW / 2, pimY + 28, "MATRIZ PIM", {
    fill: "var(--svg-label)",
    "font-family": "var(--font-mono)",
    "font-size": 13,
    "font-weight": 800,
    "text-anchor": "middle",
  });
  addText(pimGroup, pimX + pimW / 2, pimY + 46, "Interconexión Programable", {
    fill: "var(--svg-sublabel)",
    "font-family": "var(--font-mono)",
    "font-size": 9.8,
    "text-anchor": "middle",
  });
  addText(pimGroup, pimX + pimW / 2, pimY + 66, "39 canales / LAB", {
    fill: "var(--svg-block-pim-stroke)",
    "font-family": "var(--font-mono)",
    "font-size": 10.5,
    "font-weight": 700,
    "text-anchor": "middle",
  });

  // Crossbar graphic inside PIM
  for (let i = 0; i < 7; i++) {
    const y = pimY + 94 + i * 30;
    el("line", {
      x1: pimX + 20,
      y1: y,
      x2: pimX + pimW - 20,
      y2: y,
      stroke: "var(--svg-block-pim-stroke)",
      "stroke-width": 1.2,
      "stroke-opacity": 0.45,
    }, pimGroup);
  }
  for (let j = 0; j < 6; j++) {
    const x = pimX + 32 + j * 28;
    el("line", {
      x1: x,
      y1: pimY + 86,
      x2: x,
      y2: pimY + 286,
      stroke: "var(--svg-block-pim-stroke)",
      "stroke-width": 1.2,
      "stroke-opacity": 0.35,
    }, pimGroup);
  }

  addText(pimGroup, pimX + pimW / 2, pimY + 314, `Señales enrutadas: ${ctx.inputsUsed + ctx.outputsUsed}`, {
    fill: "var(--svg-label)",
    "font-family": "var(--font-mono)",
    "font-size": 9.8,
    "font-weight": 600,
    "text-anchor": "middle",
  });
  pimGroup.addEventListener("mouseenter", () => {
    onStatus(
      "Matriz de Interconexión Programable (PIM): distribuye entradas dedicadas y retroalimentaciones entre LAB1 y LAB2 (39 canales por LAB sin colisiones)."
    );
  });

  // Helper to render LAB1 (left) and LAB2 (right)
  function drawLab(labTitle, x, pins, mcStart) {
    const labW = 304;
    const labY = 128;
    const labH = 338;
    const usedOuts = pins.filter((p) => ctx.outputByPin.has(p)).length;
    const usedIns = pins.filter((p) => !ctx.outputByPin.has(p) && ctx.inputByPin.has(p)).length;

    el("rect", {
      x,
      y: labY,
      width: labW,
      height: labH,
      rx: 12,
      fill: "var(--svg-block-idle-fill)",
      stroke: usedOuts > 0 ? "var(--svg-block-used-stroke)" : "var(--svg-block-idle-stroke)",
      "stroke-width": 2,
    }, svg);

    addText(svg, x + 14, labY + 24, `${labTitle} (MC${mcStart}–MC${mcStart + 15})`, {
      fill: "var(--svg-label)",
      "font-family": "var(--font-mono)",
      "font-size": 11.5,
      "font-weight": 700,
    });
    addText(svg, x + labW - 14, labY + 24, `${usedOuts}/16 sal · ${usedIns} ent`, {
      fill: usedOuts > 0 ? "var(--svg-block-used-stroke)" : "var(--svg-sublabel)",
      "font-family": "var(--font-mono)",
      "font-size": 10,
      "font-weight": 700,
      "text-anchor": "end",
    });

    // Sub-header for PTM steering
    el("rect", {
      x: x + 12,
      y: labY + 34,
      width: labW - 24,
      height: 24,
      rx: 5,
      fill: "var(--svg-chip-fill)",
      stroke: "var(--svg-block-idle-stroke)",
      "stroke-width": 1,
    }, svg);
    addText(svg, x + labW / 2, labY + 49.5, "Matriz AND 78×80 PTs · Product Term Allocator", {
      fill: "var(--svg-sublabel)",
      "font-family": "var(--font-mono)",
      "font-size": 9.4,
      "text-anchor": "middle",
    });

    // 16 macrocells in a 2×8 grid
    pins.forEach((pin, idx) => {
      const col = idx % 2;
      const row = Math.floor(idx / 2);
      const cw = 136;
      const ch = 29;
      const cx = x + 12 + col * (cw + 8);
      const cy = labY + 66 + row * (ch + 4);
      const outInfo = ctx.outputByPin.get(pin);
      const inInfo = ctx.inputByPin.get(pin);
      const isOut = Boolean(outInfo);
      const isIn = !isOut && Boolean(inInfo);

      const mcCell = el("g", { class: "pld-cell" }, svg);
      el("rect", {
        x: cx,
        y: cy,
        width: cw,
        height: ch,
        rx: 5,
        fill: isOut
          ? "var(--svg-block-used-fill)"
          : isIn
          ? "var(--svg-block-pim-fill)"
          : "var(--svg-chip-fill)",
        stroke: isOut
          ? "var(--svg-block-used-stroke)"
          : isIn
          ? "var(--svg-block-pim-stroke)"
          : "var(--svg-block-idle-stroke)",
        "stroke-width": isOut || isIn ? 1.5 : 1,
      }, mcCell);

      const mcNum = mcStart + idx;
      addText(mcCell, cx + 6, cy + 12, `MC${mcNum} P${pin}`, {
        fill: "var(--svg-label)",
        "font-family": "var(--font-mono)",
        "font-size": 8.9,
        "font-weight": 700,
      });

      const sub = isOut
        ? `${truncate(outInfo.signal, 11)} (${outInfo.ptsUsed}PT)`
        : isIn
        ? `IN: ${truncate(inInfo.signal, 11)}`
        : "libre";
      addText(mcCell, cx + 6, cy + 23.5, sub, {
        fill: isOut ? "var(--svg-block-used-stroke)" : isIn ? "var(--svg-block-pim-stroke)" : "var(--svg-sublabel)",
        "font-family": "var(--font-mono)",
        "font-size": 8.8,
        "font-weight": isOut || isIn ? 700 : 500,
      });

      mcCell.addEventListener("mouseenter", () => {
        if (isOut) {
          onStatus(
            `${labTitle} · MC${mcNum} (Pin ${pin}): salida '${outInfo.signal}' · ${outInfo.registered ? "D-FF" : "COMB"} · ${outInfo.ptsUsed} PTs (5 ded + PTM steering)`
          );
        } else if (isIn) {
          onStatus(`${labTitle} · MC${mcNum} (Pin ${pin}): usada como entrada I/O '${inInfo.signal}' hacia PIM.`);
        } else {
          onStatus(`${labTitle} · MC${mcNum} (Pin ${pin}): macrocelda I/O disponible (5 PTs dedicados + préstamo PTM).`);
        }
      });
    });
  }

  drawLab("LAB 1", 34, ctx.spec.lab1Pins, 1);
  drawLab("LAB 2", 602, ctx.spec.lab2Pins, 17);

  // Bidirectional bus links LAB1 <-> PIM <-> LAB2
  [210, 295, 380].forEach((y) => {
    el("line", { x1: 338, y1: y, x2: pimX, y2: y, stroke: "var(--svg-block-pim-stroke)", "stroke-width": 2.2 }, svg);
    el("line", { x1: pimX + pimW, y1: y, x2: 602, y2: y, stroke: "var(--svg-block-pim-stroke)", "stroke-width": 2.2 }, svg);
  });

  // Top CLK/IN bus into PIM
  el("line", { x1: width / 2, y1: topY + 46, x2: width / 2, y2: pimY, stroke: "var(--svg-block-clk-stroke)", "stroke-width": 2 }, svg);

  return svg;
}

/**
 * Main entry point to render the active PLD/CPLD SVG block diagram.
 */
export function renderPldBlockDiagram(container, device, plan, planError, plaStats, onStatus = () => {}) {
  container.innerHTML = "";
  const ctx = buildUsageContext(device, plan, planError, plaStats);

  const svg = device === "CY37032"
    ? renderCy37032Diagram(ctx, onStatus)
    : renderGalDiagram(ctx, onStatus);

  container.appendChild(svg);
  onStatus(
    planError
      ? `⚠ Error de asignación en ${device}: ${planError}`
      : `${ctx.spec.title} · Modo ${ctx.mode} · Entradas: ${ctx.inputsUsed}/${ctx.spec.maxInputs} · Salidas/Macroceldas: ${ctx.outputsUsed}/${ctx.spec.maxOutputs} — Pasa el cursor sobre cualquier bloque o macrocelda para inspeccionar.`
  );
  return svg;
}
