# yap: ideas

Features yap might grow. Nothing here is designed or decided. An idea that gets worked out moves into `DESIGN.md` or an ADR in `docs/adr/`.

## Local script interface

A Card listing the scripts a Project defines, so you can run one without remembering its name or typing it.

- Read them from the files that already define them: `package.json` scripts, `Makefile` targets, `justfile` recipes, `Cargo.toml` aliases, executables in `scripts/`.
- Running one opens a Terminal whose Program is that script, in the Project's folder.
- Open questions: does a finished script's Terminal stay open to show its output and exit code? Can you pin the ones you run often? Should an Agent be able to see and start them too?

## Docker interface

A Card showing the Docker containers on the machine, or the ones the Project's `compose.yaml` starts.

- Each container with its status, image and ports; start, stop and restart it.
- Open its logs, or a shell inside it (`docker exec`), as a Terminal.
- Open questions: talk to the Docker socket directly or shell out to the `docker` CLI? Limit it to the Project's compose services, or show everything? What about Podman and OrbStack?
