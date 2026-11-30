.PHONY: run clean deploy install

run:
	cargo build --package galaxy-intro
	cargo run --bin galaxy-oss --features gui

# Explicit cleanup; deploy and install preserve Cargo build artifacts.
clean:
	cargo clean

deploy:
	./script/build-and-upload-hermes.sh

install:
	./script/build-and-install-to-applications.sh
