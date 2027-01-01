# Keine persönlichen Ordnernamen in die fertigen Dateien schreiben.
# Keep personal folder names out of the finished files.
export RUSTFLAGS="--remap-path-prefix=$PWD=/src --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo --remap-path-prefix=$HOME=/home"
