# Backlog

## Verify VPNd.io subscription support

VPNd.io verification is deferred beyond v0.1.0. With an authorized subscription,
identify the response format and check whether skeen-sub can import it and
validate the result with sing-box. Use synthetic fixtures for any compatibility
changes.

## Optional maximum age for stale subscription data

The MVP keeps using the last accepted snapshot after a failed provider refresh.
It reports `stale` and the age of the snapshot without applying an expiry.

Revisit an optional per-source maximum age after gaining experience with real
provider outages. Define whether expiry blocks publication of a new candidate,
how to report it, and how an operator can recover. Preserve the current
published configuration when expiry blocks an update.
