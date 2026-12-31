# Build on x86_64 Amazon Linux 2023 for Lambda's glibc ABI.
TARGET := x86_64-unknown-linux-gnu
binary = target/$(TARGET)/release/$(package)
.PHONY: build-Service build-Signup

build-Service: package := gallery-api
build-Signup: package := gallery-signup
build-Service build-Signup:
	@test -n "$(ARTIFACTS_DIR)"
	@if grep -q '^[[:space:]]*std::process::ExitCode::FAILURE$$' gallery/$(subst gallery-,,$(package))/src/main.rs; then \
		echo "$(package): placeholder entry point, build blocked" >&2; exit 1; \
	fi
	cargo build --locked --release --target $(TARGET) --target-dir target -p $(package) --bin $(package)
	@versions=$$(LC_ALL=C readelf --wide --version-info "$(binary)") && \
	printf '%s\n' "$$versions" | awk '\
		/Name: GLIBC_/ { \
			seen = 1; split($$3, v, /[_.]/); \
			if ($$3 !~ /^GLIBC_2\.[0-9]+(\.[0-9]+)?$$/ || v[3] > 34 || (v[3] == 34 && v[4] > 0)) { \
				print "$(package): incompatible with AL2023 glibc 2.34:", $$3; bad = 1 \
			} \
		} \
		END { if (!seen) print "$(package): missing GLIBC version requirements"; exit (!seen || bad) }' >&2
	install -Dm755 "$(binary)" "$(ARTIFACTS_DIR)/bootstrap"
