# Build on x86_64 Amazon Linux 2023 for Lambda's glibc ABI.
TARGET := x86_64-unknown-linux-gnu
.PHONY: build-Service build-Signup

build-Service: package := gallery-api
build-Signup: package := gallery-signup
build-Service build-Signup:
	@test -n "$(ARTIFACTS_DIR)"
	@if grep -q '^[[:space:]]*std::process::ExitCode::FAILURE$$' gallery/$(subst gallery-,,$(package))/src/main.rs; then \
		echo "$(package): placeholder entry point, build blocked" >&2; exit 1; \
	fi
	cargo build --locked --release --target $(TARGET) --target-dir target -p $(package) --bin $(package)
	install -Dm755 "target/$(TARGET)/release/$(package)" "$(ARTIFACTS_DIR)/bootstrap"
