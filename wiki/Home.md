# SigmaOS-sysctl

Kernel runtime parameter management

**Status:** Implemented · rust · GPL-3.0-or-later

## Component Contract

- **Provides:** `sigmaos-sysctl`, `sysctl`, `kernel-params`
- **Depends on:** none declared
- **Test evidence:** `component-ci workflow runs fmt/clippy/build/test`

## Modules

- `conf`

## Overview

Kernel runtime parameter management for SigmaOS — set, persist, and validate sysctl-style parameters.

## Features

- **Parameter Store**: Dotted-name parameters (`net.ipv4.ip_forward`, `kernel.hostname`)
- **Type Validation**: String, integer, boolean with optional bounds
- **Persistence**: Parameters marked persistent are applied at boot
- **Prefix Listing**: Filter parameters by namespace prefix
- **JSON State**: `$XDG_STATE_HOME/sigmaos/sysctl.json`

## CLI

```
sigmaos-sysctl get <name>
sigmaos-sysctl set <name> <value>
sigmaos-sysctl list [prefix]
sigmaos-sysctl remove <name>
sigmaos-sysctl path
```

## Build & Test

```sh
cargo build
cargo test
```

## What's next

- Harden edge cases, extend differential tests against the reference behavior, and wire the component into the ISO image / dependent suites.
- Agent entry points: `AGENTS.md` (rules), `STATUS.md` (current state + fleet connections), `COMPONENT.toml` (contract), `wiki/` (full docs).

## See Also

- [SigmaOS-system-services](https://github.com/AaryanSinghChauhan09/SigmaOS-system-services) — system-services — SysV init script catalog and status
- [SigmaOS-privilege-manager](https://github.com/AaryanSinghChauhan09/SigmaOS-privilege-manager) — SigmaOS privilege manager for sudo/doas-like privilege escalation

## Links

- [Repository](https://github.com/AaryanSinghChauhan09/SigmaOS-sysctl)
- [README](../README.md) · [AGENTS](../AGENTS.md) · [COMPONENT.toml](../COMPONENT.toml)
- [SigmaOS Fleet Registry](https://github.com/AaryanSinghChauhan09/SigmaOS)
- [SigmaOS Documentation](https://github.com/AaryanSinghChauhan09/SigmaOS/wiki)
