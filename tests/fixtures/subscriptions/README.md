# Synthetic VLESS subscriptions

These fixtures represent two hypothetical sources. All hosts are reserved
`.invalid` names. UUIDs and the public key are dummy values.

| File | Scenario |
|---|---|
| `vless-plain.txt` | Plain URI list with VLESS over WebSocket and TLS |
| `vless-base64.txt` | Base64 feed with VLESS over TCP and Reality |
| `vless-base64.decoded.txt` | Reference text for the Base64 feed |
| `vps-mock.txt` | Synthetic VLESS/gRPC/TLS and Hysteria2/TLS profiles |
| `sing-box-template.json` | Local template for running the offline generator |
| `sing-box-groups-template.json` | Selector and URL test groups with a local DNS server |
| `sing-box-expected.json` | Example output with both nodes, a selector and a local routing rule |

Both feeds use the display name `Mock Node` to exercise tag collisions.
The output illustrates structure and routing. Its tags do not establish an
identity scheme for the implementation.

The shape follows the
[Xray share link proposal](https://github.com/XTLS/Xray-core/discussions/716)
and the [sing-box VLESS schema](https://sing-box.sagernet.org/en/docs/configuration/outbound/vless/).
A live BlancVPN response was imported separately as a Base64-encoded list of
VLESS TCP/REALITY profiles and passed `sing-box check`. VPNd.io remains
unverified. See the [backlog](../../../BACKLOG.md).
