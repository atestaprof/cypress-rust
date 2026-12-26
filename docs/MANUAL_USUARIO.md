# Manual de Usuario — `espresso-rs` (`v0.2.0`)

Guía práctica paso a paso para sintetizar diseños digitales combinacionales y secuenciales (`.prs` o `.pla`), minimizar su lógica booleana con **Berkeley Espresso 2.3 en WebAssembly**, planificar sus pines físicos (`GAL16V8`, `GAL22V10` o `CY37032VP44`) y descargar el mapa de fusibles **JEDEC (`.jed`)** listo para programar en hardware.

- **Aplicación web (100% local en navegador, cero servidor):** [https://atestaprof.github.io/cypress-rust/](https://atestaprof.github.io/cypress-rust/)
- **Recorrido guiado interactivo (`? Guía rápida`, 100% offline):** [https://atestaprof.github.io/cypress-rust/?tour=1](https://atestaprof.github.io/cypress-rust/?tour=1)
- **Conversión previa de VHDL (`.vhd`) a `.prs`:** consulta las secciones [Paquete Portátil para Estudiantes (`vhd2prs`)](../README.md#paquete-portátil-para-estudiantes-vhd2prs) y [Guía en Debian (Trixie / Forky con Flatpak WoW64)](../README.md#guía-de-instalación-y-conversión-vhdl-vhd2prs-en-debian-trixie--forky) en el `README.md` principal.

![Flujo completo en espresso-rs: de archivo .prs a descarga .JED](./assets/demo_flujo_jed.gif)

---

## Recorrido Interactivo Integrado (`? Guía rápida`)

En cualquier momento puedes pulsar el botón **`? Guía rápida`** ubicado en la esquina superior derecha de la aplicación (junto a **`Cambiar tema`**) o abrir directamente el enlace con parámetro **`?tour=1`**:

> **[https://atestaprof.github.io/cypress-rust/?tour=1](https://atestaprof.github.io/cypress-rust/?tour=1)**

El recorrido utiliza **Driver.js** vendoreado localmente (`./vendor/`), por lo que funciona **100% sin conexión a internet** en laboratorios, soporta navegación con teclado (`←`, `→`, `Esc`), se adapta a tema oscuro y claro, y respeta cualquier circuito `.prs` o `.pla` que ya hayas cargado sin sobrescribir tu sesión.

---

## Flujo Paso a Paso (Ejemplo Secuencial: Contador de 4 Bits `counter.prs`)

### Paso 1. Cargar archivo `.prs` (o tabla `.pla`) e inspeccionar el AST

1. Abre la aplicación web y verifica que el indicador superior muestre **`Wasm listo`** en verde.
2. Arrastra tu archivo binario `.prs` (generado a partir de tu diseño VHDL) sobre la zona punteada, o haz clic en **`Seleccionar .prs / .pla`**. Si deseas probar de inmediato sin archivos locales, pulsa **`Cargar warp_test/test.prs`**.
3. Al cargar un `.prs` (por ejemplo, `warp_test/counter.prs`), se despliega automáticamente el panel **Inspección AST (.prs)** mostrando:
   - **Entidad detectada** y conteo de nodos del árbol sintáctico.
   - **Puertos de Entrada (`.ilb`)** y **Puertos de Salida (`.ob`)** (incluyendo entradas de retroalimentación `count[3]..count[0]` y salidas registradas `count[3].d..count[0].d`).
   - **Reloj global detectado** (`CLK: clk`) y **Ecuaciones Booleanas** extraídas del diseño.

![Paso 1 — Carga de counter.prs e Inspección AST](./assets/01_carga_prs.png)

---

### Paso 2. Minimización Lógica Multi-Salida con Espresso (WASM)

Al cargar el archivo `.prs`, la aplicación genera automáticamente su representación **Berkeley `.pla`** en el panel izquierdo (**`Entrada (.pla)`**) y ejecuta la minimización heurística conjunta en milisegundos dentro de tu navegador:

- Puedes editar manualmente cualquier cubo o directiva en **`Entrada (.pla)`** y volver a minimizar pulsando **`Minimizar con Espresso (Wasm)`** (o el atajo `Ctrl`+`Enter` / `⌘`+`Enter`).
- La barra superior reporta el tiempo exacto de cómputo en milisegundos y la reducción de filas (`Filas: antes → después`).

![Paso 2 — Entrada y Salida Minimizada en formato Berkeley PLA](./assets/02_minimizacion_pla.png)

---

### Paso 3. Ecuaciones Lógicas Minimizadas (SOP)

Debajo de los editores `.pla`, el panel **Ecuaciones Lógicas Minimizadas (SOP)** traduce la cobertura minimizada a expresiones booleanas legibles en suma de productos:

- Las salidas combinacionales se expresan como `y = ...;` y las entradas a flip-flops tipo D como `<señal>.d = ...;`.
- Pulsa **`Copiar ecuaciones`** para pegarlas directamente en tu reporte de laboratorio o memoria técnica.

![Paso 3 — Ecuaciones Lógicas Minimizadas SOP](./assets/03_ecuaciones_sop.png)

---

### Paso 4. Selección de Dispositivo y Pin Planner Determinista

En el panel **Pin Planner / Mapeo Físico**, elige tu dispositivo objetivo en el selector desplegable (**`Lattice GAL16V8 (20 pines)`**, **`Lattice GAL22V10 (24 pines)`** o **`Cypress CY37032 (44 pines)`**):

- El motor `plan_pins_wasm` detecta automáticamente el modo de operación (**`Combinational`** o **`Registered`**), reserva los pines dedicados de control (`clk` en **`Pin 1 (CLK / IN0)`**) y empareja cada salida secuencial `count[i].d` con su entrada de retroalimentación `count[i]` en la misma macrocelda física.
- El diseño de dos líneas por tarjeta permite visualizar siempre el nombre íntegro de cada bit de bus y la capacidad exacta de términos producto (`8 PTs` a `16 PTs` por OLMC en `GAL22V10`).

![Paso 4 — Pin Planner automático en Lattice GAL22V10 modo Registered](./assets/04_pin_planner_auto.png)

#### Referencia rápida de badges del Pin Planner

| Badge en UI | Significado | Comportamiento en el Fitter |
| :--- | :--- | :--- |
| **`🔒 VHDL`** | Pin fijado en el código VHDL mediante `attribute pin_numbers`. | Bloqueado con prioridad sobre la auto-asignación; validado contra el chip elegido. |
| **`⚡ CLK`** / **`⚡ /OE`** | Señal asignada a un pin dedicado de reloj global o habilitación de salida. | Restringido exclusivamente a pines físicos dedicados (`Pin 1` / `Pin 11` en GAL, `10,13,32,35` en CY37032). |
| **`🔗 FB`** / **`D-FF`** *(🔄 FB)* | Par secuencial registrado: entrada de retroalimentación (`<q>`) y entrada D de macrocelda (`<q>.d`). | Ambos lados permanecen sincronizados automáticamente en el mismo pin físico de macrocelda I/O. |
| **`✋ Manual`** | Pin modificado interactivamente por el usuario en el desplegable del Pin Planner. | Sobrescribe la asignación automática o VHDL hasta pulsar **Restaurar pines automáticos**. |
| **`Auto`** | Pin colocado automáticamente por el planificador determinista en 3 pasos. | Orden 100% reproducible (`BTreeMap`/`BTreeSet`) con ajuste *best-fit* por capacidad de PTs. |

---

### Paso 5. Ajuste Manual de Pines y Validación de Restricciones

Si necesitas reacomodar el cableado físico en tu protoboard o PCB:

1. Abre el selector de cualquier señal (por ejemplo, cambiando la entrada `en` de `Pin 2 (IN1)` a `Pin 3 (IN2)`).
2. La tarjeta se marca con borde azul y el badge **`✋ Manual`**, revalidando al instante que no existan colisiones, excesos de términos producto ni violaciones de pines dedicados (`VCC`, `GND`, entradas puras vs. macroceldas I/O).
3. Para descartar todos los cambios manuales y volver al mapeo original del diseño, pulsa **`Restaurar pines automáticos`**.

![Paso 5 — Reasignación manual del pin de entrada en con badge Manual](./assets/05_pin_planner_manual.png)

---

### Paso 6. Generación y Descarga del Mapa de Fusibles (`.JED`)

Una vez validado el mapeo de pines sin advertencias:

1. Pulsa el botón azul **`Descargar .JED`** en el encabezado de **`Salida Minimizada (.pla)`**.
2. El navegador genera y descarga localmente `design.jed` en formato estándar **JESD3-C** (100% determinista byte a byte), incluyendo cabecera de dispositivo (`*QP`, `*QF`), estado base (`*F0*` / `*F1*`), direcciones exactas de fusibles (`*L`), checksum de matriz (`*C`) y checksum de transmisión, listo para abrirse en el software de tu programador universal (TL866 / XGecu, Wellon, Cypress Impulse, etc.).

![Paso 6 — Descarga directa del archivo JEDEC verificado](./assets/06_descarga_jed.png)

---

## Reproducibilidad de Capturas y Video Demo (`scripts/record_manual.py`)

Todas las capturas PNG de este manual y la animación `docs/assets/demo_flujo_jed.gif` se generan de forma automatizada y 100% offline sobre `dist/` mediante [`scripts/record_manual.py`](../scripts/record_manual.py):

```bash
# 1. Compilar el paquete estático dist/
./build_dist.sh

# 2. Crear entorno aislado para medios (ignorado por Git) e instalar dependencias
uv venv .venv_media
uv pip install --python .venv_media/bin/python playwright pillow imageio-ffmpeg
.venv_media/bin/playwright install ffmpeg

# 3. Regenerar las 6 capturas PNG, docs/assets/demo_flujo_jed.gif y tmp_media/demo_flujo_jed.mp4
.venv_media/bin/python scripts/record_manual.py            # Tema oscuro (por defecto)
.venv_media/bin/python scripts/record_manual.py --theme light  # Tema claro
```
