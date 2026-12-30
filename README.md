# WarpPLD Studio (`espresso-rs` · v0.3.0)

Entorno web EDA 100% local en el navegador (**WarpPLD Studio**) impulsado por una reimplementación segura en Rust puro (**`espresso-rs`**, compatible con `wasm32-unknown-unknown` y sin `unsafe`) del minimizador lógico heurístico **Berkeley Espresso 2.3**, con pipeline completo de síntesis inversa para archivos binarios `.prs` de Cypress Warp, **Laboratorio Visual en SVG puro** (esquemático de compuertas `NOT`/`AND`/`OR`/`D-FF` y diagramas de bloques `GAL16V8`/`GAL22V10`/`CY37032`) y generación de mapas de fusibles **JEDEC (JESD3-C)** con **Bit-Perfect Match** verificado frente al fitter propietario original (`c37kfit.exe`).

- **Aplicación en vivo (GitHub Pages):** [https://atestaprof.github.io/cypress-rust/](https://atestaprof.github.io/cypress-rust/)
- **Recorrido guiado interactivo (`? Guía rápida`, 100% offline):** [https://atestaprof.github.io/cypress-rust/?tour=1](https://atestaprof.github.io/cypress-rust/?tour=1)

---

## Arquitectura del Sistema

El siguiente diagrama interactivo muestra la arquitectura real del código versionado en `main` (`v0.3.0`, interfaz **WarpPLD Studio** sobre el motor determinista `espresso-rs`). Todo el pipeline opera de forma **100% determinista** utilizando exclusivamente estructuras ordenadas (`BTreeMap` y `BTreeSet`, cero `HashMap`/`HashSet`), garantizando asignaciones de pines y archivos `.jed` idénticos byte a byte tanto en CLI nativo como en WebAssembly:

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

| Capa arquitectónica | Módulos principales | Responsabilidad en `v0.3.0` |
| :--- | :--- | :--- |
| **Interfaces de usuario (WarpPLD Studio)** | [`www/index.html`](www/index.html), [`www/styles/`](www/styles/), [`www/js/`](www/js/), [`src/lib.rs`](src/lib.rs), [`src/bin/generate_jed.rs`](src/bin/generate_jed.rs), [`src/bin/parse_prs.rs`](src/bin/parse_prs.rs), [`build_dist.sh`](build_dist.sh), [`build_dist.ps1`](build_dist.ps1) | SPA **WarpPLD Studio** (temas `Claro`/`Lectura`/`Oscuro` persistentes, resaltado `.pla`, tarjetas SOP, **Laboratorio Visual SVG** de compuertas y bloques PLD/CPLD, Pin Planner interactivo sin backend), herramientas CLI nativas y empaquetado estático autocontenido en `dist/`. |
| **Síntesis de circuito** | [`src/prs_parser.rs`](src/prs_parser.rs), [`src/prs_to_pla.rs`](src/prs_to_pla.rs) | Decodificación del AST binario `.prs` en `BTreeMap`, extracción de puertos, ecuaciones combinacionales/secuenciales (`.d`), señales `clocks` y restricciones `attribute pin_numbers`. |
| **Minimización PLA** | [`src/pla.rs`](src/pla.rs), [`src/espresso.rs`](src/espresso.rs), [`src/cover.rs`](src/cover.rs), [`src/cube.rs`](src/cube.rs) | Parseo/emisión Berkeley `.pla` (`f`, `fd`, `fr`, `fdr`) y minimización heurística conjunta multi-salida sobre cubos posicionales de 64 bits. |
| **Dispositivo y exportación** | [`src/device.rs`](src/device.rs), [`src/jedec.rs`](src/jedec.rs), [`src/pla_to_eqn.rs`](src/pla_to_eqn.rs) | Asignación determinista de pines en 3 pasos (`resolve_pin_placement`), soporte físico `GAL16V8`/`GAL22V10`/`CY37032VP44` (modo Registered `.d` + `QBAR_REG_FB` y PIM sin colisiones), mapas JESD3-C `.jed` y ecuaciones SOP. |

- **Documentación arquitectónica detallada:** [`docs/ARQUITECTURA.md`](docs/ARQUITECTURA.md)
- **Manual de usuario paso a paso:** [`docs/MANUAL_USUARIO.md`](docs/MANUAL_USUARIO.md)
- **Mapa base de referencia:** [https://gitdiagram.com/atestaprof/cypress-rust](https://gitdiagram.com/atestaprof/cypress-rust)

---

## Interfaz Web Interactiva — WarpPLD Studio (100% Offline)

Puedes utilizar **WarpPLD Studio** directamente en tu navegador sin instalar nada, o iniciar el **recorrido guiado paso a paso** (construido con **Driver.js** vendoreado localmente, funcional incluso sin internet una vez cargado o servido desde `dist/`):

- **Aplicación en vivo:** [https://atestaprof.github.io/cypress-rust/](https://atestaprof.github.io/cypress-rust/)
- **Iniciar con tour interactivo (`? Guía rápida`):** [https://atestaprof.github.io/cypress-rust/?tour=1](https://atestaprof.github.io/cypress-rust/?tour=1)
- **Manual ilustrado paso a paso:** [`docs/MANUAL_USUARIO.md`](docs/MANUAL_USUARIO.md)

**Novedades clave en `v0.3.0`:**
- **Temas `Claro` | `Lectura` | `Oscuro`:** selector segmentado en cabecera persistido en `localStorage` (`warppld_theme`), con contraste WCAG AAA y adaptación automática de todos los diagramas SVG y el tour de Driver.js.
- **Editores `.pla` resaltados y Tarjetas SOP interactivas:** numeración de líneas, resaltado en vivo de directivas/cubos, tarjetas por salida con badges `COMB`/`D-FF` y conteo de términos producto (`PTs`).
- **Laboratorio Visual (SVG puro):**
  - *Esquemático de Compuertas Lógicas:* genera automáticamente el circuito `NOT` / `AND` / `OR` (y etapa `D-FF` para salidas `.d`) por cada salida con resaltado interactivo de rutas al pasar el cursor, zoom y exportación `.svg`.
  - *Diagramas de Bloques PLD / CPLD:* vistas arquitectónicas interactivas de **`GAL16V8`**, **`GAL22V10`** (con barras asimétricas `8..16 PTs`) y **`CY37032VP44`** (`PIM`, `LAB1`, `LAB2`) con medidores de capacidad en vivo sincronizados con el Pin Planner.

![Demostración del flujo completo en WarpPLD Studio: .prs → Espresso WASM → Laboratorio Visual SVG → Pin Planner → .JED](docs/assets/demo_flujo_jed.gif)

| Esquemático de Compuertas (SVG) | Diagramas de Bloques PLD / CPLD (SVG) |
| :---: | :---: |
| ![Esquemático SVG de compuertas con D-FF y hover](docs/assets/07_esquematico_svg.png) | ![Diagrama de bloques GAL22V10 con medidores en vivo](docs/assets/08_bloques_pld.png) |

---

## Arquitectura del Pipeline

```text
  VHDL (.vhd)
      │  (vhdlfe.exe / frontend)
      ▼
  .prs (AST binario Cypress)
      │  src/prs_parser.rs
      ▼
  Circuito booleano (Puertos + Ecuaciones combinacionales / .d)
      │  src/prs_to_pla.rs
      ▼
  .pla (Berkeley PLA)
      │  src/espresso.rs  (expand → irredundant → reduce → make_sparse)
      ▼
  .pla minimizado
      ├──► src/pla_to_eqn.rs ──► Ecuaciones booleanas SOP (.eqn)
      └──► src/jedec.rs      ──► Mapa de fusibles JESD3-C (.jed)
```

---

## Requisitos Previos e Instalación

No necesitas Wine ni los binarios propietarios de Cypress Warp para compilar, ejecutar pruebas, usar el CLI ni levantar la interfaz web.

### Linux (Debian / Ubuntu)

1. **Instalar herramientas de compilación C y Python 3** (necesario para compilar `minopt.c` mediante el crate `cc` y para servir la interfaz web):
   ```bash
   sudo apt-get update
   sudo apt-get install -y build-essential gcc curl python3
   ```

2. **Instalar Rust (`rustup`)**:
   ```bash
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   source "$HOME/.cargo/env"
   ```

3. **Instalar el target WebAssembly y `wasm-pack`**:
   ```bash
   rustup target add wasm32-unknown-unknown
   cargo install wasm-pack
   ```

4. **Compilar el paquete WebAssembly** (obligatorio antes de abrir la interfaz web):
   ```bash
   wasm-pack build --target web -- --features wasm
   ```

5. **Levantar el servidor local**:
   ```bash
   ./serve.sh
   ```
   Luego abre `http://localhost:8080/www/index.html` en tu navegador (puedes indicar otro puerto: `./serve.sh 3000`).

---

### Windows (PowerShell)

1. **Instalar Rust (`rustup`) y Python 3**:
   - Descarga e instala Rust desde [rustup.rs](https://rustup.rs/) (asegúrate de contar con *Visual Studio C++ Build Tools* si el instalador lo solicita).
   - Instala Python 3 desde [python.org](https://www.python.org/downloads/) o Microsoft Store (para el servidor web local).

2. **Instalar el target WebAssembly y `wasm-pack`**:
   ```powershell
   rustup target add wasm32-unknown-unknown
   cargo install wasm-pack
   ```

3. **Compilar el paquete WebAssembly** (obligatorio antes de abrir la interfaz web):
   ```powershell
   wasm-pack build --target web -- --features wasm
   ```

4. **Levantar el servidor local**:
   ```powershell
   python -m http.server 8080
   ```
   Luego abre `http://localhost:8080/www/index.html` en tu navegador.

---

## Uso por Línea de Comandos (CLI)

Puedes generar archivos `.jed` directamente desde cualquier archivo `.prs` sin necesidad de Wine ni binarios propietarios:

```bash
cargo run --release --bin generate_jed -- warp_test/test.prs salida.jed CY37032
```

Dispositivos soportados: `GAL16V8`, `GAL22V10` y `CY37032`.

---

## Archivos Opcionales (Solo Auditoría E2E con Cypress Warp)

Los siguientes recursos son **completamente opcionales** y están pensados únicamente para desarrolladores que cuenten con los binarios propietarios de Cypress Warp:

- [`verify_jedec.sh`](verify_jedec.sh) + carpeta externa `galaxy/` (`galaxy/warp/bin/vhdlfe.exe` y `c37kfit.exe` ejecutados vía Wine): se utilizan únicamente para regenerar archivos `.prs` desde `.vhd` o ejecutar la auditoría E2E comparando bit a bit contra el fitter propietario.
- Los fixtures `warp_test/*.prs` incluidos en el repositorio permiten ejecutar `cargo test` al 100% en cualquier máquina limpia sin `vhdlfe.exe` ni Wine.

---

## Características Soportadas

- **Parser binario `.prs` ([`src/prs_parser.rs`](src/prs_parser.rs)):**
  Decodifica el AST binario de Cypress (`PrsDocument`, `PrsNode`, `PrsField`), tablas de símbolos (`Port_syms`), referencias cruzadas (`Ref`, `SubobjectRef`) y nodos de expresiones.
- **Extracción de circuitos y expansión a `.pla` ([`src/prs_to_pla.rs`](src/prs_to_pla.rs)):**
  - **Lógica combinacional:** operadores booleanos (`AND`, `OR`, `NAND`, `NOR`, `XOR`, `XNOR`, `NOT`), literales y constantes.
  - **Lógica secuencial (Flip-Flops D):** detección de `rising_edge(clk)` / `clk'event and clk = '1'` en procesos, generando salidas de próximo estado (`.d`).
  - **Indexación de vectores:** soporte para `std_logic_vector`, indexación por bit (`sig(i)`), rangos y concatenaciones.
  - **Multiplexores y control condicional:** sentencias concurrentes `when ... else` y bloques secuenciales/combinacionales `if ... then ... elsif ... else` y `case ... is`.
- **Minimizador Espresso multi-salida ([`src/espresso.rs`](src/espresso.rs)):**
  Representación posicional en palabras de 64 bits ([`src/cube.rs`](src/cube.rs), [`src/cover.rs`](src/cover.rs)), soporte para covers `f`, `fd`, `fr` y `fdr` ([`src/pla.rs`](src/pla.rs)), y minimización heurística conjunta.
- **Exportación de ecuaciones y JEDEC 100% determinista ([`src/device.rs`](src/device.rs), [`src/jedec.rs`](src/jedec.rs)):**
  - Uso exclusivo de estructuras ordenadas (`BTreeMap` / `BTreeSet`, cero `HashMap`/`HashSet` en `src/`), garantizando asignaciones de pines y mapas `.jed` idénticos byte a byte.
  - [`src/pla_to_eqn.rs`](src/pla_to_eqn.rs): convierte el `.pla` minimizado en ecuaciones SOP legibles (`y = ...;`, `q.d = ...;`).
  - [`src/jedec.rs`](src/jedec.rs): genera archivos estándar JESD3-C (`\x02` STX, `NOTE`, `*QP`, `*QF`, `*F0`/`*F1`, bloques `*L`, checksum de fusibles `*C`, `\x03` ETX y checksum de transmisión de 16 bits) con precisión a nivel de silicio (intercalado real de columnas AND, fusibles `SYN`/`AC0`/`AC1`/`PTD`, modo Registered `.d` con retroalimentación `QBAR_REG_FB` y enrutador PIM sin colisiones) para **Lattice GAL16V8** (20 pines, 2194 fusibles), **Lattice GAL22V10** (24 pines, 5828 fusibles) y **Cypress CY37032VP44** (44 pines PLCC, 15034 fusibles con paridad bit-perfect en checksum contra `c37kfit.exe`).
- **Interfaz WebAssembly WarpPLD Studio, Laboratorio Visual SVG y Pin Planner en 3 pasos ([`src/lib.rs`](src/lib.rs), [`www/index.html`](www/index.html), [`www/styles/`](www/styles/), [`www/js/`](www/js/)):**
  Ejecución 100% local en el navegador con 3 temas persistentes (`Claro` / `Lectura` / `Oscuro` en `localStorage`), carga de `.prs`/`.pla` por drag-and-drop (y ejemplo integrado `warp_test/test.prs`), editores `.pla` con resaltado de sintaxis y números de línea, tarjetas interactivas de ecuaciones SOP (`COMB` / `D-FF` / `PTs`), **Esquemático de Compuertas SVG** (`NOT`/`AND`/`OR`/`D-FF` con *hover* y exportación `.svg`), **Diagramas de Bloques PLD/CPLD SVG** (`GAL16V8`, `GAL22V10`, `CY37032` con medidores de ocupación en vivo), selector de dispositivo, extracción completa de `attribute pin_numbers`, validación estricta de pines dedicados (`CLK`, `/OE`, `VCC`/`GND`, entradas puras vs. macroceldas I/O), badges visuales (`🔒 VHDL`, `✋ Manual`, `⚡ CLK`, `🔗 FB`, `D-FF`, `Auto`), botón *Restaurar pines automáticos* y descarga directa de `.jed`.

---

## Directivas Nativas VHDL y Auto-Ruteo (`pin_numbers`)

El compilador y el Pin Planner web soportan de forma nativa las bibliotecas y atributos de asignación física de pines de Cypress Warp. Los usuarios pueden incluir en su código VHDL:

```vhdl
library ieee;
use ieee.std_logic_1164.all;
use work.cypress.all;

entity gal_native is
    port (
        a : in  std_logic;
        b : in  std_logic;
        y : out std_logic
    );
    attribute pin_numbers of gal_native : entity is "a:13 b:10 y:2";
end gal_native;
```

También se soportan atributos por señal (`attribute pin_numbers of clk : signal is "1";`). El parser `.prs` extrae los nodos `Dobject_list` / `Attribute` y auto-selecciona automáticamente los pines físicos en el CLI (`generate_jed`) y en el Pin Planner web (mostrando la etiqueta **Fijado por VHDL** y validando compatibilidad con el chip elegido).

---

## Validación Bit-Perfect Match (E2E)

El script opcional [`verify_jedec.sh`](verify_jedec.sh) compila el diseño `.vhd` con `vhdlfe.exe` + `c37kfit.exe` (Cypress propietario, vía Wine) y lo compara bit a bit contra el pipeline puro en Rust (`prs_parser` → `prs_to_pla` → `espresso` → `jedec`), logrando **coincidencia exacta (`diff` código 0)** en la matriz completa de 15,034 fusibles y el checksum `*C` para `CY37032VP44` (`./verify_jedec.sh warp_test/gal_native.vhd`), además del soporte verificado para SPLDs `GAL16V8` y `GAL22V10`.

---

## Estructura del Proyecto

| Archivo | Descripción |
| :--- | :--- |
| `src/cube.rs` | Cubos posicionales (2 bits/variable) y cubos multivalor (`MvCube`) |
| `src/cover.rs` | Covers (`Cover`, `MvCover`), tautología, contención y complemento |
| `src/espresso.rs` | Algoritmos `expand`, `reduce`, `irredundant`, `make_sparse` |
| `src/pla.rs` | Parser y formateador de archivos Berkeley `.pla` |
| `src/prs_parser.rs` | Parser del formato binario `.prs` (AST de Cypress Warp) |
| `src/prs_to_pla.rs` | Evaluador simbólico del AST `.prs` a tabla de verdad `.pla` |
| `src/pla_to_eqn.rs` | Conversor de `.pla` a ecuaciones booleanas SOP |
| `src/device.rs` | Perfiles físicos de silicio, roles de pines y fusibles (`GAL16V8`, `GAL22V10`, `CY37032`) |
| `src/jedec.rs` | Planificador de pines en 3 pasos y generador JESD3-C (`JedecFile`, `pla_to_jedec`) |
| `src/lib.rs` | API pública y endpoints `wasm-bindgen` (`plan_pins_wasm`, `prs_pin_map_wasm`, etc.) |
| `www/index.html` | SPA **WarpPLD Studio**, integración Wasm, tour Driver.js y Pin Planner sin backend |
| `www/styles/tokens.css` | Tokens CSS de los 3 temas (`Oscuro`, `Claro`, `Lectura`), sintaxis `.pla`/SOP y paleta SVG |
| `www/styles/app.css` | Layout de WarpPLD Studio, editores resaltados, tarjetas SOP, pestañas SVG y adaptación Driver.js |
| `www/js/pla-highlighter.js` | Resaltador ligero de sintaxis Berkeley `.pla` y parser/formateador SOP en JS puro |
| `www/js/svg-schematic.js` | Generador SVG interactivo de compuertas lógicas (`NOT`, `AND`, `OR`, `D-FF`) con *hover* y exportación `.svg` |
| `www/js/svg-pld-blocks.js` | Generador SVG de diagramas de bloques `GAL16V8`, `GAL22V10` y `CY37032VP44` con ocupación en vivo |

---

## Comandos de Desarrollo

### Ejecutar suite de pruebas unitarias e integración
```bash
cargo test
```

### Verificar linting con Clippy (objetivo WASM)
```bash
cargo clippy --target wasm32-unknown-unknown --features wasm
```

### Compilar el paquete WebAssembly
```bash
wasm-pack build --target web -- --features wasm
```

### Iniciar el servidor web local
```bash
./serve.sh
```
Luego abre `http://localhost:8080/www/index.html` en tu navegador (puedes pasar otro puerto como argumento: `./serve.sh 3000`).

---

## Despliegue a Producción

Para distribuir la aplicación web como un sitio estático autónomo (sin necesidad de compilar Rust por parte de los usuarios finales), genera la carpeta autocontenida `dist/` utilizando el script correspondiente a tu sistema operativo:

### Linux / macOS
```bash
./build_dist.sh
```

### Windows (PowerShell)
```powershell
.\build_dist.ps1
```

Ambos scripts compilan el binario WebAssembly optimizado para tamaño (`opt-level = "s"`, `lto = true`), copian la interfaz web, el fixture de prueba (`warp_test/test.prs`) y los artefactos (`espresso_rs.js` y `espresso_rs_bg.wasm`) dentro de `dist/`, y reescriben las importaciones a rutas relativas (`./pkg/`).

### Publicar en GitHub Pages
1. Genera `dist/` ejecutando `./build_dist.sh` o `.\build_dist.ps1`.
2. Sube el contenido de la carpeta `dist/` a la rama `gh-pages` (o configura **GitHub Pages** desde Actions / rama estática apuntando al contenido de `dist/`).
3. Al abrir la URL publicada, toda la síntesis, minimización y generación JEDEC se ejecutará 100% en el navegador del estudiante mediante WebAssembly.

---

## Instalación desde Cero (Reproducibilidad en Linux y Windows)

### Linux (Debian / Ubuntu)
1. Instala las herramientas base de compilación, `curl`, `python3` y `git`:
   ```bash
   sudo apt update
   sudo apt install -y build-essential curl git python3 pkg-config
   ```
2. Instala Rust mediante `rustup`:
   ```bash
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   source "$HOME/.cargo/env"
   ```
3. Agrega el target WebAssembly e instala `wasm-pack`:
   ```bash
   rustup target add wasm32-unknown-unknown
   cargo install wasm-pack
   ```
4. Clona, prueba, compila y sirve localmente:
   ```bash
   git clone https://github.com/atestaprof/cypress-rust.git
   cd cypress-rust
   cargo test
   wasm-pack build --target web -- --features wasm
   ./serve.sh
   ```

### Windows (PowerShell)
1. Instala **Microsoft C++ Build Tools** (Desktop development with C++) desde Visual Studio Installer.
2. Descarga e instala Rust ejecutando `rustup-init.exe` desde [rustup.rs](https://rustup.rs/) (o vía `winget install Rustlang.Rustup`).
3. Abre una nueva ventana de **PowerShell**, agrega el target WebAssembly e instala `wasm-pack`:
   ```powershell
   rustup target add wasm32-unknown-unknown
   cargo install wasm-pack
   ```
4. Clona, prueba, compila y sirve localmente:
   ```powershell
   git clone https://github.com/atestaprof/cypress-rust.git
   cd cypress-rust
   cargo test
   wasm-pack build --target web --release -- --features wasm
   python -m http.server 8080
   ```
   Luego abre `http://localhost:8080/www/index.html` en tu navegador.

---

## Paquete Portátil para Estudiantes (`vhd2prs`)

Para que los estudiantes conviertan sus archivos `.vhd` a `.prs` sin instalar toda la suite de Cypress Warp, puedes empaquetar la utilidad ligera `vhd2prs` ejecutando:

```bash
./build_student_bundle.sh
```

Esto genera `student_bundle/vhd2prs/` y el archivo comprimido `student_bundle/vhd2prs_portable.zip` (incluyendo únicamente `vhdlfe.exe`, `vhdl.msg`, `warp.rc`, `lib/ieee/`, `lib/common/`, `ejemplo_compuerta.vhd`, `vhd2prs.bat`, `vhd2prs.sh` y `LEEME_ESTUDIANTES.txt`).

**Flujo para el estudiante:**
1. Escribir su diseño `.vhd` usando `use work.cypress.all;` y `attribute pin_numbers`.
2. Arrastrar el `.vhd` encima de **`vhd2prs.bat`** en Windows (o ejecutar `./vhd2prs.sh archivo.vhd` en Linux/macOS con Wine) para generar `<nombre>.prs`.
3. Arrastrar el `.prs` resultante en **`https://atestaprof.github.io/cypress-rust/`** y descargar el `.jed`.

---

## Guía de Instalación y Conversión VHDL (`vhd2prs`) en Debian (Trixie / Forky)

El paquete portátil `vhd2prs` utiliza el frontend clásico de Cypress (`vhdlfe.exe`), el cual es un ejecutable de Windows de **32 bits (x86)**, para compilar archivos `.vhd` hacia el formato intermedio `.prs`.

### ⚠️ Diagnóstico del Problema en Debian Trixie / Forky
En versiones modernas de Debian (`Trixie` y `Forky`), intentar instalar Wine de forma tradicional mediante `apt` (`wine`, `wine32:i386` o `winehq-stable`) suele fallar por dos motivos principales:
1. **Conflictos de dependencias multilib (`i386`):** La habilitación de paquetes de 32 bits entra en conflicto con librerías del sistema base de 64 bits (como `libabsl` y paquetes de entorno de escritorio como LibreOffice o GIMP), provocando errores de resolución en `apt`.
2. **Paquetes virtuales sin candidato:** En ramas en desarrollo como `Forky`, los metapaquetes `wine` y `wine64` pueden aparecer como virtuales sin proveedor directo en los repositorios estándar.

### ✅ Solución Recomendada: Wine Aislado (WoW64) mediante Flatpak
Para evitar romper dependencias del sistema operativo y ejecutar binarios de 32 bits sin instalar librerías `i386` en el host, se utiliza **Flatpak** con la rama **WoW64** de Wine (`wow64-24.08`).

---

### Paso 1: Limpiar repositorios externos previos (Opcional)
Si intentaste instalar WineHQ previamente y tienes repositorios externos generando conflictos, elimínalos antes de continuar:

```bash
sudo rm -f /etc/apt/sources.list.d/*winehq*
sudo rm -f /etc/apt/keyrings/*winehq* /usr/share/keyrings/*winehq*
sudo apt update
```

---

## Historial de Versiones (Changelog)

### `v0.3.0` — WarpPLD Studio: Rediseño Visual, 3 Temas y Laboratorio Visual SVG (2026-12-30)
> **Integridad del motor Rust/Wasm:** Este lanzamiento es 100% frontend/documentación. El motor `espresso-rs` (`src/`, `Cargo.toml` `0.2.0`, `pkg/` y `dist/pkg/`) permanece intacto, con paridad verificada **byte a byte (SHA-256)** en todos los archivos `.JED` generados.

- **Nueva identidad visual `WarpPLD Studio`:** Encabezado académico con emblema vectorial, badge `espresso-rs · Wasm`, favicon SVG embebido, barra compacta de pipeline en 4 etapas y métricas enriquecidas (tiempo, reducción `%` de cubos y modo activo).
- **Sistema de 3 temas con persistencia (`www/styles/tokens.css`):** Selector segmentado **`Claro` | `Lectura` | `Oscuro`** guardado en `localStorage` (`warppld_theme`), con contraste WCAG AAA y estilizado automático en todos los SVGs y popovers de `Driver.js`.
- **Editores `.pla` resaltados y Tarjetas SOP interactivas (`www/js/pla-highlighter.js`):** Numeración de líneas y resaltado de sintaxis en vivo (directivas, comentarios y cubos de entrada/salida) + tarjetas por salida con badges `COMB`/`D-FF`, conteo de `PTs`, copia por ecuación y alternancia a texto plano.
- **Laboratorio Visual en SVG puro (`www/js/svg-schematic.js` y `www/js/svg-pld-blocks.js`):**
  - *Esquemático de Compuertas Lógicas:* renderizado automático de `NOT`, `AND`, `OR`, etapa `D-FF` (para salidas `.d`) y constantes `0`/`1`, con resaltado interactivo de rutas al pasar el cursor, zoom y descarga `.svg` tematizada.
  - *Diagramas de Bloques PLD / CPLD:* vistas didácticas para **`GAL16V8`**, **`GAL22V10`** (con barras asimétricas reales de `8..16 PTs` y lazo `Q̄`) y **`CY37032VP44`** (`PIM`, `LAB1` `MC1–MC16`, `LAB2` `MC17–MC32`), medidores de capacidad en vivo y sincronización instantánea con ediciones manuales del Pin Planner.
- **Correcciones de pulido y documentación multimedia:** Fix de *overflow* en chips largos de `Inspección AST (.prs)`, tour guiado de 9 pasos incluyendo el Laboratorio Visual SVG, soporte `--theme dark|light|reading` en [`scripts/record_manual.py`](scripts/record_manual.py) y regeneración completa de capturas y `demo_flujo_jed.gif`.

### `v0.2.0` — Síntesis Determinista, Pin Planner en 3 Pasos y Precisión de Silicio (2026-12-25)
- **Motor 100% determinista:** Eliminación total de `HashMap`/`HashSet` en `src/` (migración completa a `BTreeMap`/`BTreeSet`), garantizando salidas `.jed` y asignaciones de pines idénticas byte a byte en todas las plataformas.
- **Planificador de pines en 3 pasos y pines dedicados:** Extracción completa de `attribute pin_numbers` (soporte para concatenación `&`, rangos de buses y normalización `sig(i)` $\rightarrow$ `sig[i]`), validación estricta de pines dedicados (`CLK`, `/OE`, `VCC`/`GND`, entradas puras vs. macroceldas I/O) y reporte de errores estructurados en Rust/WASM (`plan_pins_wasm`).
- **Correcciones a nivel de silicio (`GAL16V8`, `GAL22V10`, `CY37032`):** Intercalado real de columnas AND, direcciones exactas de fusibles `SYN`/`AC0`/`AC1`/`PTD`, soporte de modo Registered (`.d`) con retroalimentación `QBAR_REG_FB`, y enrutador PIM sin colisiones para `CY37032VP44` (paridad bit-perfect en checksum contra `c37kfit.exe`).
- **Interfaz WebAssembly (`www/index.html`):** Nuevo Pin Planner con layout en dos líneas (sin truncado de nombres de buses largos ni capacidad de PTs), badges visuales (`🔒 VHDL`, `✋ Manual`, `⚡ CLK`, `🔗 FB`, `D-FF`, `Auto`), botón *Restaurar pines automáticos* y carga resiliente de `warp_test/test.prs` tanto en `dist/` (GitHub Pages) como en `./serve.sh`.
- **Tour interactivo guiado 100% offline (`www/vendor/`, `?tour=1`):** Recorrido paso a paso en español integrado con **Driver.js `v1.3.1`** vendoreado localmente (`driver.css` y `driver.js.iife.js`), disparable desde el botón **`? Guía rápida`** o compartiendo la URL `?tour=1`, adaptado a temas claro/oscuro y con carga inteligente no destructiva de `warp_test/test.prs`.
- **Documentación técnica y manual multimedia reproducible:** Diagrama de arquitectura Mermaid interactivo ([`docs/ARQUITECTURA.md`](docs/ARQUITECTURA.md)), manual de usuario ilustrado ([`docs/MANUAL_USUARIO.md`](docs/MANUAL_USUARIO.md)) y generador automatizado offline con Playwright + Pillow + FFmpeg ([`scripts/record_manual.py`](scripts/record_manual.py)).
- **Calidad y empaquetado:** 51 pruebas unitarias y de integración en verde (`cargo test`), 0 warnings en `cargo clippy` (nativo y `wasm32-unknown-unknown`) y blindaje de scripts (`build_dist.sh`, `build_dist.ps1`, `build_student_bundle.sh`, `serve.sh`, `verify_jedec.sh`).

### `v0.1.0` — Lanzamiento Inicial
- Reimplementación segura en Rust (`#![forbid(unsafe_code)]`) de Berkeley Espresso 2.3 multi-salida, parser binario `.prs` de Cypress Warp, exportación SOP/JEDEC inicial e interfaz WebAssembly local.
