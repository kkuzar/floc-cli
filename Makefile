.NOTPARALLEL:
.PHONY: all test
all:
	mkdir -p bin
	cd rust && cargo build --locked --release -j 2
	cp rust/target/release/floc-rust bin/

test: all
	cd rust && cargo test --locked -j 2
	python3 tests/contract.py
	python3 tests/languages.py
	bash tests/notarize.sh
