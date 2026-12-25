#!/usr/bin/env bash
set -euo pipefail

# Sirve la raíz del repositorio en localhost para que www/index.html pueda importar ../pkg/espresso_rs.js
PORT="${1:-8080}"
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

if [[ ! -f "${ROOT_DIR}/pkg/espresso_rs.js" || ! -f "${ROOT_DIR}/pkg/espresso_rs_bg.wasm" ]]; then
  echo "Error: No se encontraron pkg/espresso_rs.js y pkg/espresso_rs_bg.wasm." >&2
  echo "Compila primero el paquete WebAssembly ejecutando:" >&2
  echo "  wasm-pack build --target web -- --features wasm" >&2
  echo "O bien genera la distribución completa con:" >&2
  echo "  ./build_dist.sh" >&2
  exit 1
fi

if ! command -v python3 >/dev/null 2>&1; then
  echo "Error: python3 no está disponible en PATH." >&2
  exit 1
fi

echo "Servidor local iniciado en:"
echo "  -> http://127.0.0.1:${PORT}/www/index.html"
echo ""
cd "${ROOT_DIR}"
exec python3 -m http.server --bind 127.0.0.1 "${PORT}"
