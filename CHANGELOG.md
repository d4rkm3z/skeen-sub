# Changelog

## 0.1.0

- Generate sing-box candidates from local URI lists and Base64 feeds, with
  support for selected VLESS and Hysteria2 profiles and `chrome` or `firefox`
  VLESS uTLS fingerprints. VLESS TCP/REALITY accepts the explicit
  `headerType=none` default.
- Import distinct profiles that share a host and port, merging profiles with
  identical connection settings within each source.
- Assign several sources to existing `selector` and `urltest` groups while
  preserving local DNS, routes, and default selections.
- Refresh local or HTTPS feeds, retain each source's last accepted snapshot,
  and report stale data and its age.
- Validate candidates with sing-box and switch configuration and source
  snapshots together during publication and rollback.
- Build static Linux ARM64 and x86-64 archives with SHA-256 checksums in
  GitHub Actions.

The [release guide](docs/release.md) covers installation and the CLI contract.
The [KN-1811 lab notes](docs/keenetic-kn-1811.md) document emulator coverage.
