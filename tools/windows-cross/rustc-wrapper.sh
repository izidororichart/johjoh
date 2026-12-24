#!/bin/sh
# GPUI's build script only compiles its shaders when it runs on Windows.
# Hand rustc the ones tools/cross-windows.ps1 compiled, where GPUI looks.
case " $* " in
*" --crate-name gpui_windows "*) cp /shaders/shaders_bytes.rs "$OUT_DIR/shaders_bytes.rs" || exit 1 ;;
esac
exec "$@"
