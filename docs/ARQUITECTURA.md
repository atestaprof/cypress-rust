# Arquitectura del Sistema — WarpPLD Studio (`espresso-rs` · `v0.3.0`)

Documento técnico de referencia para la arquitectura interna de **WarpPLD Studio** sobre el motor determinista **`espresso-rs`** (`v0.3.0`). Describe exclusivamente los módulos, binarios CLI, interfaz WebAssembly (incluyendo el Laboratorio Visual SVG puro), fixtures y scripts de empaquetado versionados en la rama `main` del repositorio.

- **Mapa interactivo de referencia:** [https://gitdiagram.com/atestaprof/cypress-rust](https://gitdiagram.com/atestaprof/cypress-rust)

---

## 1. Diagrama General de Arquitectura

```mermaid
flowchart TB
    Designer(["Diseñador"]):::toneIndigo
    PrsFile["Archivo PRS (.prs)"]:::toneIndigo
    PlaFile["Archivo PLA (.pla)"]:::toneIndigo

    subgraph UI["Interfaces de usuario"]
        WebUI["www/ — WarpPLD Studio (3 temas, .pla resaltado, SVG Compuertas/PLD y Pin Planner)"]:::toneBlue
        WasmAPI["src/lib.rs — Puente wasm-bindgen y plan_pins_wasm"]:::toneBlue
        CliJed["src/bin/generate_jed.rs — CLI nativo PRS a JEDEC"]:::toneBlue
        CliPrs["src/bin/parse_prs.rs — Inspector CLI de nodos AST"]:::toneBlue
        DistBuild["build_dist.sh y build_dist.ps1 — Empaquetado estático dist/"]:::toneBlue
    end

    subgraph Synth["Síntesis de circuito"]
        PrsParser["src/prs_parser.rs — AST binario PrsDocument en BTreeMap"]:::toneAmber
        PrsToPla["src/prs_to_pla.rs — BoolExpr, clocks y attribute pin_numbers en BTreeMap/BTreeSet"]:::toneAmber
    end

    subgraph Min["Minimización PLA"]
        PlaMod["src/pla.rs — Parser y emisor Berkeley PLA tipos f, fd, fr, fdr"]:::toneMint
        EspressoMod["src/espresso.rs — Bucle heurístico EXPAND, IRREDUNDANT, REDUCE y MAKE_SPARSE"]:::toneMint
        CoverMod["src/cover.rs — Álgebra Cover y MvCover: tautología y complemento"]:::toneMint
        CubeMod["src/cube.rs — Cubos posicionales de 64 bits Cube y MvCube"]:::toneMint
    end

    subgraph Export["Dispositivo y exportación"]
        DeviceMod["src/device.rs — Geometría física GAL16V8, GAL22V10 y CY37032VP44"]:::toneRose
        JedecMod["src/jedec.rs — resolve_pin_placement en 3 pasos, Registered .d + QBAR_REG_FB, PIM y JESD3-C"]:::toneRose
        EqnMod["src/pla_to_eqn.rs — Formateador de ecuaciones booleanas SOP y .d"]:::toneRose
    end

    JedFile["Archivo JEDEC (.jed — determinista byte a byte)"]:::toneIndigo
    SopOut["Ecuaciones SOP (.eqn y .d)"]:::toneIndigo

    %% Entradas del diseñador y archivos fuente
    Designer -->|"Carga .prs/.pla y ajusta pines"| WebUI
    Designer -->|"Ejecuta síntesis con --pin-map"| CliJed
    Designer -->|"Inspecciona objetos raíz"| CliPrs
    PrsFile -->|"Bytes binarios .prs"| WebUI
    PrsFile -->|"Bytes binarios .prs"| CliJed
    PrsFile -->|"Stream binario .prs"| CliPrs
    PlaFile -->|"Tabla Berkeley .pla"| WebUI
    DistBuild -->|"Publica index.html, pkg/ y warp_test/test.prs"| WebUI

    %% Orquestación WebAssembly y bucle interactivo del Pin Planner
    WebUI -->|"Invoca endpoints WASM"| WasmAPI
    WebUI -->|"plan_pins_wasm: VHDL + pines dedicados + manualPinOverrides"| WasmAPI
    WasmAPI -->|"PinPlacement validado o JedecError estructurado"| WebUI
    WasmAPI -->|"parse_prs_summary, prs_to_pla_wasm, prs_pin_map_wasm"| PrsParser

    %% Orquestación CLI nativo
    CliJed -->|"PrsDocument::from_bytes"| PrsParser
    CliPrs -->|"PrsParser::read_pobject"| PrsParser

    %% Flujo secuencial completo de datos
    PrsParser -->|"AST determinista PrsDocument"| PrsToPla
    PrsToPla -->|"Tabla .pla (.ilb, .ob y salidas registradas .d)"| PlaMod
    PrsToPla -->|"Metadatos ordenados: clocks y attribute pin_numbers"| WasmAPI
    PrsToPla -->|"circuit.clocks y pin_assignments"| CliJed
    PlaFile -->|"Lectura directa .pla"| PlaMod
    WasmAPI -->|"run_espresso"| PlaMod
    CliJed -->|"minimize_pla"| PlaMod

    PlaMod -->|"Covers multi-salida ON / DC / OFF"| EspressoMod
    EspressoMod -->|"Contención, tautología y complemento"| CoverMod
    CoverMod -->|"Operaciones bit a bit u64"| CubeMod

    %% Salida de minimización hacia ecuaciones y fitter JEDEC
    EspressoMod -->|"PLA minimizado"| EqnMod
    EspressoMod -->|"PLA minimizado"| JedecMod
    WasmAPI -->|"plan_pins_wasm y pla_to_jedec_wasm"| JedecMod
    WasmAPI -->|"pla_to_eqn_wasm"| EqnMod
    CliJed -->|"pla_to_jedec_with_clocks"| JedecMod
    DeviceMod -->|"DeviceConfig, columnas AND, fusibles SYN/AC0/AC1/PTD y canales PIM"| JedecMod

    %% Artefactos finales
    JedecMod -->|"Mapa de fusibles *L y checksum *C"| JedFile
    EqnMod -->|"Expresiones SOP legibles"| SopOut

    %% Estilos compatibles con modo claro y oscuro (paleta GitDiagram)
    classDef toneBlue fill:#dbeafe,stroke:#2563eb,stroke-width:1.5px,color:#0f172a
    classDef toneAmber fill:#fef3c7,stroke:#d97706,stroke-width:1.5px,color:#0f172a
    classDef toneMint fill:#d1fae5,stroke:#059669,stroke-width:1.5px,color:#0f172a
    classDef toneRose fill:#ffe4e6,stroke:#e11d48,stroke-width:1.5px,color:#0f172a
    classDef toneIndigo fill:#e0e7ff,stroke:#4f46e5,stroke-width:1.5px,color:#0f172a

    %% Enlaces interactivos hacia archivos versionados en main
    click PrsFile "https://github.com/atestaprof/cypress-rust/blob/main/warp_test/test.prs" "Fixture binario warp_test/test.prs"
    click WebUI "https://github.com/atestaprof/cypress-rust/blob/main/www/index.html" "Interfaz web y Pin Planner (www/index.html)"
    click WasmAPI "https://github.com/atestaprof/cypress-rust/blob/main/src/lib.rs" "API pública y puente WASM (src/lib.rs)"
    click CliJed "https://github.com/atestaprof/cypress-rust/blob/main/src/bin/generate_jed.rs" "CLI generador JEDEC (src/bin/generate_jed.rs)"
    click CliPrs "https://github.com/atestaprof/cypress-rust/blob/main/src/bin/parse_prs.rs" "CLI inspector AST PRS (src/bin/parse_prs.rs)"
    click DistBuild "https://github.com/atestaprof/cypress-rust/blob/main/build_dist.sh" "Script de empaquetado estático (build_dist.sh)"
    click PrsParser "https://github.com/atestaprof/cypress-rust/blob/main/src/prs_parser.rs" "Parser binario PRS (src/prs_parser.rs)"
    click PrsToPla "https://github.com/atestaprof/cypress-rust/blob/main/src/prs_to_pla.rs" "Síntesis PRS a PLA y atributos VHDL (src/prs_to_pla.rs)"
    click PlaMod "https://github.com/atestaprof/cypress-rust/blob/main/src/pla.rs" "Parser y formateador Berkeley PLA (src/pla.rs)"
    click EspressoMod "https://github.com/atestaprof/cypress-rust/blob/main/src/espresso.rs" "Minimizador heurístico Espresso (src/espresso.rs)"
    click CoverMod "https://github.com/atestaprof/cypress-rust/blob/main/src/cover.rs" "Covers y cálculo de tautología/complemento (src/cover.rs)"
    click CubeMod "https://github.com/atestaprof/cypress-rust/blob/main/src/cube.rs" "Representación posicional de cubos (src/cube.rs)"
    click DeviceMod "https://github.com/atestaprof/cypress-rust/blob/main/src/device.rs" "Geometría física de silicio PLD/CPLD (src/device.rs)"
    click JedecMod "https://github.com/atestaprof/cypress-rust/blob/main/src/jedec.rs" "Planificador en 3 pasos y emisor JESD3-C (src/jedec.rs)"
    click EqnMod "https://github.com/atestaprof/cypress-rust/blob/main/src/pla_to_eqn.rs" "Conversor PLA a ecuaciones SOP (src/pla_to_eqn.rs)"
```

---

## 2. Flujo Nativo CLI vs. Flujo Navegador WebAssembly

El núcleo de la biblioteca (`espresso-rs`) no utiliza bloques `unsafe` (`#![deny(unsafe_code)]`), hilos del sistema operativo ni acceso directo a disco (`std::fs`), operando íntegramente sobre buffers en memoria (`&[u8]` / `&str`). Esto permite compartir exactamente el mismo motor entre dos puntos de entrada:

### A. Flujo Nativo por Línea de Comandos (`src/bin/`)
- **[`src/bin/generate_jed.rs`](../src/bin/generate_jed.rs):** Ejecuta el pipeline directo de extremo a extremo sobre archivos locales:
  1. Lee los bytes del archivo `.prs` y construye `PrsDocument::from_bytes`.
  2. Extrae `PrsCircuit` mediante `extract_circuit` (entradas, salidas combinacionales y registradas `.d`, señales de reloj `circuit.clocks` y atributos `circuit.pin_assignments`) y genera la tabla de verdad con `circuit_to_pla`.
  3. Minimiza la cobertura multi-salida con `minimize_pla` (`src/pla.rs` $\rightarrow$ `src/espresso.rs`) y opcionalmente exporta un archivo `.pla` con cabeceras `#$ DEVICE` / `#$ PINS` (`--emit-cyp-pla`).
  4. Resuelve el mapeo físico combinando `--pin-map <json>` (o las restricciones VHDL extraídas del `.prs`) con `DeviceConfig` y emite el archivo JESD3-C final mediante `pla_to_jedec_with_clocks`.
- **[`src/bin/parse_prs.rs`](../src/bin/parse_prs.rs):** Herramienta de diagnóstico para recorrer secuencialmente los objetos raíz de un stream binario `.prs` (`PrsParser::read_pobject`) hasta la marca `EOF (0x1a)`.

### B. Flujo Interactivo en Navegador WebAssembly (`www/index.html` $\leftrightarrow$ `src/lib.rs`)
Cuando se compila con `--features wasm`, [`src/lib.rs`](../src/lib.rs) expone siete endpoints `wasm-bindgen` consumidos por [`www/index.html`](../www/index.html) sin ningún servidor backend:
1. **`parse_prs_summary(bytes)`** y **`prs_pin_map_wasm(bytes)`**: Decodifican metadatos de la entidad VHDL, listas de puertos, ecuaciones simbólicas, lista `clocks` y mapa JSON de restricciones `attribute pin_numbers`.
2. **`prs_to_pla_wasm(bytes)`** y **`run_espresso(pla_text)`**: Generan la tabla `.pla` y ejecutan la minimización heurística conjunta en milisegundos dentro del navegador.
3. **`pla_to_eqn_wasm(pla_text)`**: Renderiza las ecuaciones booleanas SOP minimizadas (incluyendo ecuaciones secuenciales `<señal>.d`).
4. **Bucle interactivo `plan_pins_wasm(pla_text, device_name, pin_map_json, clocks_json)`**: Cada vez que se carga un diseño, se cambia el dispositivo (`GAL16V8`, `GAL22V10` o `CY37032`) o el usuario modifica un pin manualmente (`manualPinOverrides`), la SPA combina `vhdlPinMap` + `manualPinOverrides` y consulta a Rust para validar restricciones, emparejar retroalimentaciones `<q>` $\leftrightarrow$ `<q>.d` y actualizar badges (`🔒 VHDL`, `✋ Manual`, `⚡ CLK`, `🔗 FB`, `D-FF`, `Auto`) en filas de dos líneas sin truncado.
5. **`pla_to_jedec_wasm(pla_text, device_name, pin_map_json)`**: Genera bajo demanda el archivo `.jed` listo para descargar y grabar.

---

## 3. Determinismo Absoluto Byte a Byte (`BTreeMap` / `BTreeSet`)

Toda la base de código en `src/` prescinde por completo de contenedores con semillas aleatorias (`HashMap` y `HashSet`), empleando exclusivamente estructuras ordenadas (`BTreeMap` y `BTreeSet`) e iteradores indexados deterministas:

- **Tabla de objetos AST (`src/prs_parser.rs`):** `PrsDocument::objects` almacena cada nodo indexado por tupla ordenada `(file_id, object_id)` en un `BTreeMap<(u8, u32), PrsNode>`.
- **Extracción simbólica y restricciones (`src/prs_to_pla.rs`):** Las asignaciones de señales, relojes detectados, expansión de buses (`sig(i)` normalizado a `sig[i]`), concatenaciones (`&`) y atributos `pin_numbers` se consolidan en `BTreeMap` y `BTreeSet`, preservando un orden canónico de columnas `.ilb` y `.ob`.
- **Minimización heurística (`src/cube.rs`, `src/cover.rs`, `src/espresso.rs`):** Los cubos multivalor se empacan en palabras `u64` (2 bits por variable de entrada) y los desempates de pesos en `expand`, `irredundant`, `reduce` y `make_sparse` siguen índices estables.
- **Emisión JESD3-C (`src/jedec.rs`):** La colocación de pines, el enrutamiento de canales, los bloques de fusibles `*L` y los checksums de fusibles (`*C`) y de transmisión producen salidas **idénticas byte a byte** entre ejecuciones nativas (`x86_64`, `aarch64`) y `wasm32-unknown-unknown`.

---

## 4. Planificador de Pines en 3 Pasos y Arquitectura Física de Silicio

El motor [`resolve_pin_placement`](../src/jedec.rs) (`src/jedec.rs`) junto con los perfiles de [`src/device.rs`](../src/device.rs) aplican las reglas eléctricas y geométricas reales de cada dispositivo antes de programar la matriz de fusibles:

### Las 3 fases de `resolve_pin_placement`
1. **Paso A — Pines dedicados y restricciones duras:** Detecta automáticamente si el circuito es secuencial (presencia de salidas `.d` o señales en `explicit_clocks`), conmuta el modo físico del dispositivo (p. ej. `Gal16V8Mode::Registered` frente a `Gal16V8Mode::Simple`), reserva el pin global de reloj (`CLK`) y `/OE` dedicado cuando aplica, enlaza cada par secuencial `<q>` (entrada de retroalimentación en `.ilb`) con `<q>.d` (salida registrada en `.ob`) y bloquea todas las restricciones explícitas provenientes de `attribute pin_numbers` o de `manualPinOverrides`.
2. **Paso B — Validación eléctrica y topológica estricta:** Rechaza con variantes tipadas de `JedecError` cualquier pin fuera de rango, asignación sobre pines de alimentación o sin conexión (`VCC`, `GND`, `NC`), señales de reloj fuera de pines dedicados de `CLK`, `/OE` fuera del Pin 11 en `GAL16V8` modo Registered, entradas asignadas a pines sin camino de entrada, salidas en pines de entrada pura, colisiones de dos señales distintas en el mismo pin o desajustes entre `<q>` y `<q>.d`.
3. **Paso C — Auto-asignación determinista:** Coloca las salidas libres restantes (aplicando ajuste *best-fit* por capacidad de términos producto en las macroceldas asimétricas de `GAL22V10`, de `8` a `16 PTs`) y luego asigna las entradas libres priorizando pines de entrada dedicada antes de ocupar macroceldas I/O disponibles.

### Capacidades a nivel de silicio por familia

| Dispositivo | Encapsulado y Fusibles | Arquitectura Física Modelada en `src/device.rs` y `src/jedec.rs` |
| :--- | :--- | :--- |
| **`GAL16V8`** | DIP 20 pines · `2194` fusibles (`*F0*`) | Modos `Simple`, `Complex` y `Registered` (`SYN`, `AC0`, `AC1`, `PTD`, `XOR`), Pin 1 dedicado a `CLK` y Pin 11 a `/OE` en modo Registered, límite de `7`/`8 PTs` por OLMC y retroalimentación registrada `QBAR_REG_FB`. |
| **`GAL22V10`** | DIP 24 pines · `5828` fusibles (`*F0*`) | Intercalado físico real de columnas en el arreglo AND, Pin 1 (`CLK`/`IN0`), distribución asimétrica de capacidad por macrocelda (`8`, `10`, `12`, `14` y `16 PTs`), fusibles `S0`/`S1` por OLMC y retroalimentación secuencial `.d` (`QBAR_REG_FB`). |
| **`CY37032VP44`** | PLCC 44 pines · `15034` fusibles (`*F1*`) | Dos bloques lógicos (`LAB1` y `LAB2`, 32 macroceldas `MC1`–`MC32`), 4 entradas/relojes dedicados (`10`, `13`, `32`, `35`) + entrada pura (`33`), *PTM steering* y **enrutador PIM sin colisiones** sobre los 39 canales de interconexión por LAB. |

---

## 5. Empaquetado Estático sin Backend y Carga Resiliente (`dist/` y `gh-pages`)

El despliegue web no requiere servidor de aplicaciones ni compilación en tiempo de ejecución por parte del usuario final:

- **Scripts multiplataforma ([`build_dist.sh`](../build_dist.sh) y [`build_dist.ps1`](../build_dist.ps1)):**
  1. Compilan el crate hacia `wasm32-unknown-unknown` en perfil `--release` (`opt-level = "s"`, `lto = true`) mediante `wasm-pack build --target web --release -- --features wasm`.
  2. Construyen un directorio limpio `dist/` (eliminando cualquier `.DS_Store`) y reescriben la ruta del módulo ES (`../pkg/espresso_rs.js` $\rightarrow$ `./pkg/espresso_rs.js`) en `dist/index.html`.
  3. El árbol estático publicado en la rama **`gh-pages`** consta exactamente de **12 archivos** 100% autocontenidos y funcionales offline:
     - `.nojekyll` (desactiva procesamiento Jekyll en GitHub Pages)
     - `index.html` (interfaz SPA **WarpPLD Studio**, 3 temas, Pin Planner y tour guiado `?tour=1`)
     - `styles/tokens.css` y `styles/app.css` (paletas `Oscuro`/`Claro`/`Lectura`, sintaxis `.pla`/SOP y estilos SVG)
     - `js/pla-highlighter.js` (resaltador `.pla` y parser/formateador SOP)
     - `js/svg-schematic.js` (esquemático de compuertas `NOT`/`AND`/`OR`/`D-FF` interactivo en SVG)
     - `js/svg-pld-blocks.js` (diagramas de bloques `GAL16V8`/`GAL22V10`/`CY37032` con ocupación en vivo)
     - `pkg/espresso_rs.js` (puente JS generado por `wasm-bindgen`)
     - `pkg/espresso_rs_bg.wasm` (motor Rust compilado a WebAssembly, sin cambios respecto a `v0.2.0`)
     - `vendor/driver.css` (hoja de estilos local de Driver.js `v1.3.1`)
     - `vendor/driver.js.iife.js` (motor local del recorrido interactivo `? Guía rápida`)
     - `warp_test/test.prs` (fixture binario de demostración inmediata)
- **Carga resiliente de `warp_test/test.prs` con fallback:**
  En [`www/index.html`](../www/index.html), tanto el botón de ejemplo como la carga automática no destructiva del tour guiado consultan primero `./warp_test/test.prs` (resuelto directamente cuando se sirve `dist/` localmente o desde GitHub Pages) y, si reciben un estado HTTP no exitoso, aplican fallback automático hacia `../warp_test/test.prs` (resuelto cuando se sirve la raíz del repositorio en modo desarrollo con [`serve.sh`](../serve.sh)).
