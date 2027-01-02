# Keep CodeUri free of workspace files even if the source template is packaged.
.PHONY: build-Service build-Signup
build-Service build-Signup:
	@test -f ../../Cargo.toml || { echo 'Run sam build --build-in-source from the workspace root' >&2; exit 1; }
	$(MAKE) -C ../.. $@
