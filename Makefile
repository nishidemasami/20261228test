# Build on x86_64 Amazon Linux 2023 for Lambda's glibc ABI.
TARGET := x86_64-unknown-linux-gnu
binary = target/$(TARGET)/release/$(package)
.PHONY: build-Service build-Signup

build-Service: package := gallery-api
build-Signup: package := gallery-signup
build-Service build-Signup:
	@test -n "$(ARTIFACTS_DIR)"
	@if grep -v '^[[:space:]]*//' "gallery/$(subst gallery-,,$(package))/src/main.rs" | grep -q 'ExitCode::FAILURE'; then \
		echo "$(package): placeholder entry point, build blocked" >&2; exit 1; \
	fi
	cargo build --locked --release --target $(TARGET) --target-dir target -p $(package) --bin $(package)
	@header=$$(LC_ALL=C readelf --file-header "$(binary)") && \
	printf '%s\n' "$$header" | awk '\
		/^[[:space:]]*Class:[[:space:]]+ELF64$$/ { elf64 = 1 } \
		/^[[:space:]]*Machine:[[:space:]]+Advanced Micro Devices X86-64$$/ { x86_64 = 1 } \
		END { if (!elf64 || !x86_64) { print "$(package): expected Linux x86_64 ELF64 binary"; exit 1 } }' >&2
	@versions=$$(LC_ALL=C readelf --wide --version-info "$(binary)") && \
	printf '%s\n' "$$versions" | awk '\
		{ \
			for (i = 1; i < NF; i++) { \
				if ($$i == "Name:" && $$(i + 1) ~ /^GLIBC_/) { \
					sym = $$(i + 1); seen = 1; n = split(sym, v, /[_.]/); \
					minor = (n >= 3) ? (v[3] + 0) : 0; \
					patch = (n >= 4) ? (v[4] + 0) : 0; \
					if (sym !~ /^GLIBC_2\.[0-9]+(\.[0-9]+)?$$/ || minor > 34 || (minor == 34 && patch > 0)) { \
						print "$(package): incompatible with AL2023 glibc 2.34:", sym; bad = 1 \
					} \
				} \
			} \
		} \
		END { if (!seen) print "$(package): missing GLIBC version requirements"; exit (!seen || bad) }' >&2
	install -Dm755 "$(binary)" "$(ARTIFACTS_DIR)/bootstrap"
