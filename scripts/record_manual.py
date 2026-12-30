#!/usr/bin/env python3
"""
Generador reproducible del Manual Multimedia de Usuario para WarpPLD Studio (espresso-rs · v0.3.0).

Levanta un servidor HTTP estático aislado sobre `dist/` (100% offline), ejecuta el
flujo completo con `warp_test/counter.prs` en Chromium headless (Playwright),
captura 8 pantallas en `docs/assets/` (incluyendo el Laboratorio Visual SVG:
Esquemático de Compuertas y Bloques PLD/CPLD), valida la descarga real del
archivo `.jed` (`*L` y `*C`), y exporta:
  - `docs/assets/demo_flujo_jed.gif` (960px, 10 fps, palettegen/paletteuse < 3.5 MB)
  - `tmp_media/demo_flujo_jed.mp4`   (copia MP4 H.264 no rastreada en Git)

Uso:
  python3 scripts/record_manual.py
  python3 scripts/record_manual.py --theme light
  python3 scripts/record_manual.py --theme reading
"""

from __future__ import annotations

import argparse
import contextlib
import functools
import http.server
import io
import shutil
import subprocess
import sys
import threading
from pathlib import Path
from typing import Iterator, List, Optional

from PIL import Image
from playwright.sync_api import Page, sync_playwright

VIEWPORT = {"width": 1280, "height": 800}
GIF_MAX_BYTES = int(3.5 * 1024 * 1024)


class QuietStaticHandler(http.server.SimpleHTTPRequestHandler):
    """Manejador HTTP silencioso anclado a `dist/`."""

    def log_message(self, format: str, *args: object) -> None:  # noqa: A002
        return


@contextlib.contextmanager
def serve_dist_directory(dist_dir: Path) -> Iterator[str]:
    """Sirve `dist_dir` en 127.0.0.1 sobre un puerto efímero libre (puerto 0)."""
    handler_cls = functools.partial(QuietStaticHandler, directory=str(dist_dir))
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler_cls)
    host, port = server.server_address[:2]
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    try:
        yield f"http://{host}:{port}/index.html"
    finally:
        server.shutdown()
        server.server_close()
        thread.join(timeout=3.0)


def resolve_ffmpeg_binary() -> Optional[str]:
    """Localiza `ffmpeg` en PATH, rutas habituales de Homebrew o `imageio_ffmpeg`."""
    for candidate in (
        shutil.which("ffmpeg"),
        "/opt/homebrew/bin/ffmpeg",
        "/usr/local/bin/ffmpeg",
    ):
        if candidate and Path(candidate).is_file():
            return candidate
    try:
        import imageio_ffmpeg  # type: ignore[import-not-found]

        exe = imageio_ffmpeg.get_ffmpeg_exe()
        if exe and Path(exe).is_file():
            return exe
    except Exception:
        pass
    return None


def smooth_scroll_to(
    page: Page,
    selector: Optional[str],
    offset: int = -20,
    pause_ms: int = 950,
    fallback_frames: Optional[List[bytes]] = None,
) -> None:
    """Desplaza suavemente el viewport hacia `selector` (o al tope si es `None`)."""
    if selector is None:
        page.evaluate("window.scrollTo({ top: 0, behavior: 'smooth' });")
    else:
        page.evaluate(
            """({ sel, off }) => {
                const el = document.querySelector(sel);
                if (!el) return;
                const y = Math.max(0, el.getBoundingClientRect().top + window.scrollY + off);
                window.scrollTo({ top: y, behavior: 'smooth' });
            }""",
            {"sel": selector, "off": offset},
        )
    steps = max(2, pause_ms // 200)
    step_ms = pause_ms // steps
    for _ in range(steps):
        page.wait_for_timeout(step_ms)
        if fallback_frames is not None:
            fallback_frames.append(page.screenshot(type="png"))


def hold_pause(
    page: Page,
    pause_ms: int,
    fallback_frames: Optional[List[bytes]] = None,
) -> None:
    """Mantiene una pausa legible en el video capturando cuadros de respaldo."""
    steps = max(1, pause_ms // 250)
    step_ms = pause_ms // steps
    for _ in range(steps):
        page.wait_for_timeout(step_ms)
        if fallback_frames is not None:
            fallback_frames.append(page.screenshot(type="png"))


def convert_webm_with_ffmpeg(
    ffmpeg_bin: str,
    webm_path: Path,
    gif_path: Path,
    mp4_path: Path,
) -> None:
    """Convierte `.webm` a `.gif` optimizado (< 3.5 MB) y copia `.mp4` H.264."""
    attempts = [
        (10, 960, 96, "none", "full"),
        (10, 960, 64, "none", "full"),
        (8, 960, 48, "none", "diff"),
        (7, 840, 36, "none", "diff"),
        (6, 800, 32, "none", "diff"),
        (5, 760, 28, "none", "diff"),
    ]
    for fps, width, max_colors, dither_mode, stats_mode in attempts:
        vf = (
            f"fps={fps},scale={width}:-1:flags=lanczos,"
            f"split[s0][s1];"
            f"[s0]palettegen=max_colors={max_colors}:stats_mode={stats_mode}[p];"
            f"[s1][p]paletteuse=dither={dither_mode}:diff_mode=rectangle"
        )
        subprocess.run(
            [
                ffmpeg_bin,
                "-y",
                "-loglevel",
                "error",
                "-i",
                str(webm_path),
                "-vf",
                vf,
                "-loop",
                "0",
                str(gif_path),
            ],
            check=True,
        )
        if gif_path.stat().st_size <= GIF_MAX_BYTES:
            break

    subprocess.run(
        [
            ffmpeg_bin,
            "-y",
            "-loglevel",
            "error",
            "-i",
            str(webm_path),
            "-vf",
            "scale=1280:800:flags=lanczos",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-crf",
            "22",
            "-movflags",
            "+faststart",
            str(mp4_path),
        ],
        check=True,
    )


def build_gif_with_pillow(frames_png: List[bytes], gif_path: Path) -> None:
    """Fallback puro en Pillow si `ffmpeg` no está instalado en el sistema."""
    if not frames_png:
        raise RuntimeError("No se capturaron cuadros para el fallback GIF con Pillow.")

    resized: List[Image.Image] = []
    for raw in frames_png:
        with Image.open(io.BytesIO(raw)) as im:
            rgb = im.convert("RGB")
            target_h = int(round(rgb.height * (960.0 / rgb.width)))
            small = rgb.resize((960, target_h), Image.Resampling.LANCZOS)
            quant = small.quantize(colors=128, method=Image.Quantize.MEDIANCUT)
            resized.append(quant)

    resized[0].save(
        gif_path,
        save_all=True,
        append_images=resized[1:],
        duration=240,
        loop=0,
        optimize=True,
    )


def launch_chromium(playwright_obj: object):
    """Inicia Chromium headless de Playwright (con fallback al canal Chrome local)."""
    chromium = getattr(playwright_obj, "chromium")
    try:
        return chromium.launch(headless=True)
    except Exception as first_err:
        try:
            return chromium.launch(headless=True, channel="chrome")
        except Exception:
            raise first_err


def record_manual(theme: str) -> None:
    repo_root = Path(__file__).resolve().parent.parent
    dist_dir = repo_root / "dist"
    dist_index = dist_dir / "index.html"
    counter_prs = repo_root / "warp_test" / "counter.prs"
    assets_dir = repo_root / "docs" / "assets"
    tmp_media_dir = repo_root / "tmp_media"
    raw_video_dir = tmp_media_dir / "_raw_video"

    if not dist_index.is_file():
        raise FileNotFoundError(
            f"No existe {dist_index}. Ejecuta primero ./build_dist.sh."
        )
    if not counter_prs.is_file():
        raise FileNotFoundError(f"No existe el fixture requerido: {counter_prs}")

    assets_dir.mkdir(parents=True, exist_ok=True)
    if raw_video_dir.exists():
        shutil.rmtree(raw_video_dir)
    raw_video_dir.mkdir(parents=True, exist_ok=True)

    ffmpeg_bin = resolve_ffmpeg_binary()
    fallback_frames: Optional[List[bytes]] = [] if ffmpeg_bin is None else None

    recorded_webm: Optional[Path] = None

    with serve_dist_directory(dist_dir) as app_url, sync_playwright() as p:
        print(f"[1/4] Servidor estático offline activo en {app_url}")
        browser = launch_chromium(p)
        context = browser.new_context(
            viewport=VIEWPORT,
            record_video_dir=str(raw_video_dir),
            record_video_size=VIEWPORT,
            accept_downloads=True,
        )
        page = context.new_page()
        page.goto(app_url, wait_until="networkidle")

        # Esperar inicialización completa del motor WebAssembly
        page.wait_for_function(
            """() => {
                const el = document.getElementById('wasm-status-text');
                return el && el.textContent.trim() === 'Wasm listo';
            }""",
            timeout=15000,
        )

        # Seleccionar tema solicitado (dark por omisión: dark | light | reading)
        current_theme = page.evaluate(
            "document.documentElement.getAttribute('data-theme') || 'dark'"
        )
        if current_theme != theme:
            page.click(f'[data-theme-choice="{theme}"]')
            page.wait_for_timeout(350)

        hold_pause(page, 900, fallback_frames)

        # ------------------------------------------------------------------
        # 1. Carga de warp_test/counter.prs + Inspección AST (.prs)
        # ------------------------------------------------------------------
        print("[2/4] Ejecutando flujo interactivo con warp_test/counter.prs...")
        page.set_input_files("#prs-file-input", str(counter_prs))
        page.wait_for_selector("#prs-inspector.visible", timeout=10000)
        page.wait_for_function(
            """() => {
                const lbl = document.getElementById('prs-file-label');
                return lbl && lbl.textContent.includes('counter.prs') && lbl.textContent.includes('CLK: clk');
            }""",
            timeout=10000,
        )
        smooth_scroll_to(page, None, pause_ms=950, fallback_frames=fallback_frames)
        hold_pause(page, 1000, fallback_frames)
        page.screenshot(path=str(assets_dir / "01_carga_prs.png"))
        print("  ✔ 01_carga_prs.png")

        # ------------------------------------------------------------------
        # 2. Minimización PLA (Entrada .pla, Salida Minimizada .pla y botón)
        # ------------------------------------------------------------------
        page.click("#run-btn")
        smooth_scroll_to(
            page, "#pla-editors-section", offset=-86, pause_ms=900, fallback_frames=fallback_frames
        )
        hold_pause(page, 950, fallback_frames)
        page.screenshot(path=str(assets_dir / "02_minimizacion_pla.png"))
        print("  ✔ 02_minimizacion_pla.png")

        # ------------------------------------------------------------------
        # 3. Ecuaciones Lógicas Minimizadas (SOP — Tarjetas interactivas)
        # ------------------------------------------------------------------
        smooth_scroll_to(
            page,
            "#eqn-panel",
            offset=-72,
            pause_ms=950,
            fallback_frames=fallback_frames,
        )
        hold_pause(page, 1000, fallback_frames)
        page.screenshot(path=str(assets_dir / "03_ecuaciones_sop.png"))
        print("  ✔ 03_ecuaciones_sop.png")

        # ------------------------------------------------------------------
        # 3b. Laboratorio Visual (SVG) — Esquemático de Compuertas + Hover
        # ------------------------------------------------------------------
        smooth_scroll_to(
            page,
            "#visual-lab-panel",
            offset=-72,
            pause_ms=950,
            fallback_frames=fallback_frames,
        )
        page.wait_for_selector("#schematic-viewport svg.schematic-svg", timeout=10000)
        first_and = page.locator("#schematic-viewport svg .gate-group[data-term-idx='0']").first
        first_and.hover()
        hold_pause(page, 1100, fallback_frames)
        page.screenshot(path=str(assets_dir / "07_esquematico_svg.png"))
        print("  ✔ 07_esquematico_svg.png")

        # ------------------------------------------------------------------
        # 3c. Laboratorio Visual (SVG) — Bloques PLD/CPLD (GAL22V10 + preview CY37032)
        # ------------------------------------------------------------------
        page.click("#tab-pld-btn")
        page.wait_for_selector("#pld-viewport svg.pld-svg", timeout=10000)
        page.click('[data-pld-device="GAL22V10"]')
        smooth_scroll_to(
            page,
            "#pld-capacity-grid",
            offset=-72,
            pause_ms=700,
            fallback_frames=fallback_frames,
        )
        hold_pause(page, 1000, fallback_frames)
        page.screenshot(path=str(assets_dir / "08_bloques_pld.png"))
        print("  ✔ 08_bloques_pld.png")

        # Mostrar brevemente CY37032 en el video y volver a GAL22V10
        page.click('[data-pld-device="CY37032"]')
        hold_pause(page, 850, fallback_frames)
        page.click('[data-pld-device="GAL22V10"]')
        hold_pause(page, 450, fallback_frames)

        # ------------------------------------------------------------------
        # 4. Pin Planner automático en Lattice GAL22V10 (Modo: Registered)
        # ------------------------------------------------------------------
        page.select_option("#device-selector", "GAL22V10")
        page.wait_for_function(
            """() => {
                const meta = document.getElementById('pin-planner-meta');
                const clkSel = document.querySelector('select[data-norm-signal="clk"][data-role="clock"]');
                const enSel = document.querySelector('select[data-norm-signal="en"][data-role="input"]');
                return meta && meta.textContent.includes('Modo: Registered')
                    && clkSel && clkSel.value === '1'
                    && enSel && enSel.value === '2';
            }""",
            timeout=10000,
        )
        smooth_scroll_to(
            page,
            "#pin-planner-panel",
            offset=-72,
            pause_ms=1000,
            fallback_frames=fallback_frames,
        )
        hold_pause(page, 1150, fallback_frames)
        page.screenshot(path=str(assets_dir / "04_pin_planner_auto.png"))
        print("  ✔ 04_pin_planner_auto.png")

        # ------------------------------------------------------------------
        # 5. Cambio manual del pin de `en` -> Pin 3 (`✋ Manual`)
        # ------------------------------------------------------------------
        en_selector = 'select[data-norm-signal="en"][data-role="input"]'
        page.select_option(en_selector, "3")
        page.wait_for_function(
            """() => {
                const enSel = document.querySelector('select[data-norm-signal="en"][data-role="input"]');
                if (!enSel || enSel.value !== '3') return false;
                const row = enSel.closest('.pin-row');
                return row && row.classList.contains('pin-manual-locked') && row.textContent.includes('Manual');
            }""",
            timeout=10000,
        )
        hold_pause(page, 1300, fallback_frames)
        page.screenshot(path=str(assets_dir / "05_pin_planner_manual.png"))
        print("  ✔ 05_pin_planner_manual.png")

        # ------------------------------------------------------------------
        # 6. Descarga y verificación real del archivo .JED (*L y *C)
        # ------------------------------------------------------------------
        smooth_scroll_to(
            page,
            "#pla-editors-section",
            offset=-76,
            pause_ms=1000,
            fallback_frames=fallback_frames,
        )
        hold_pause(page, 850, fallback_frames)

        verified_jed_path = tmp_media_dir / "_verified_counter.jed"
        with page.expect_download(timeout=10000) as download_info:
            page.click("#download-jed-btn")
        download = download_info.value
        download.save_as(str(verified_jed_path))

        jed_text = verified_jed_path.read_text(encoding="utf-8", errors="replace")
        if "*L" not in jed_text or "*C" not in jed_text:
            raise AssertionError(
                "El archivo .JED descargado no contiene bloques *L o checksum *C."
            )
        verified_jed_path.unlink(missing_ok=True)

        hold_pause(page, 1100, fallback_frames)
        page.screenshot(path=str(assets_dir / "06_descarga_jed.png"))
        print("  ✔ 06_descarga_jed.png (JEDEC verificado con *L y *C)")

        # ------------------------------------------------------------------
        # Cierre del video: mostrar brevemente `? Guía rápida` (Driver.js)
        # ------------------------------------------------------------------
        smooth_scroll_to(page, None, pause_ms=900, fallback_frames=fallback_frames)
        page.click("#tour-btn")
        page.wait_for_selector(".driver-popover", timeout=5000)
        hold_pause(page, 1350, fallback_frames)
        page.click(".driver-popover-next-btn")
        hold_pause(page, 1250, fallback_frames)
        page.keyboard.press("Escape")
        hold_pause(page, 600, fallback_frames)

        video_obj = page.video
        page.close()
        context.close()
        if video_obj is not None:
            target_webm = raw_video_dir / "recording.webm"
            video_obj.save_as(str(target_webm))
            recorded_webm = target_webm
        browser.close()

    # ----------------------------------------------------------------------
    # Optimización de medios (GIF < 3.5 MB en docs/assets/ + MP4 en tmp_media/)
    # ----------------------------------------------------------------------
    gif_out = assets_dir / "demo_flujo_jed.gif"
    mp4_out = tmp_media_dir / "demo_flujo_jed.mp4"

    print("[3/4] Optimizando video y generando docs/assets/demo_flujo_jed.gif...")
    if ffmpeg_bin and recorded_webm and recorded_webm.is_file():
        convert_webm_with_ffmpeg(ffmpeg_bin, recorded_webm, gif_out, mp4_out)
    elif fallback_frames:
        print("  [Aviso] ffmpeg no encontrado; aplicando cuantización GIF con Pillow.")
        build_gif_with_pillow(fallback_frames, gif_out)
    else:
        raise RuntimeError("No se encontró video .webm ni cuadros de respaldo.")

    # Limpieza de artefactos temporales en tmp_media/ (conservando solo .mp4)
    if raw_video_dir.exists():
        shutil.rmtree(raw_video_dir)

    gif_size_mb = gif_out.stat().st_size / (1024 * 1024)
    if gif_out.stat().st_size > GIF_MAX_BYTES:
        raise AssertionError(
            f"El GIF generado ({gif_size_mb:.2f} MB) excede el límite de 3.50 MB."
        )

    print(
        f"[4/4] Completado exitosamente:\n"
        f"  - GIF optimizado : {gif_out} ({gif_size_mb:.2f} MB)\n"
        + (f"  - Copia MP4      : {mp4_out}\n" if mp4_out.is_file() else "")
        + f"  - Capturas PNG   : 8 archivos en {assets_dir}"
    )


def parse_args(argv: Optional[List[str]] = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Graba capturas PNG y GIF/MP4 del flujo completo de WarpPLD Studio (espresso-rs)."
    )
    parser.add_argument(
        "--theme",
        choices=("dark", "light", "reading"),
        default="dark",
        help="Tema visual de la interfaz durante la grabación (dark, light o reading; por defecto: dark).",
    )
    return parser.parse_args(argv)


if __name__ == "__main__":
    args = parse_args()
    try:
        record_manual(theme=args.theme)
    except Exception as exc:
        print(f"[ERROR] {exc}", file=sys.stderr)
        sys.exit(1)
