# Security boundaries

Apply the sections relevant to the exposed operations and transport. Check the target revision's [authorization specification](https://modelcontextprotocol.io/specification/2026-07-28/basic/authorization) and [security guidance](https://modelcontextprotocol.io/docs/2026-07-28/tutorials/security/security_best_practices); use the corresponding documents for older revisions.

## Identity and access

- Authenticate remote callers and authorize each operation and target. Bind stored handles and results to the caller; a session or task ID is not a credential. Test cross-user access and insufficient permissions.
- Validate token issuer, intended audience, expiry, and required scopes. Do not pass incoming tokens to upstream services as a substitute for their authorization flow. For API proxies, check consent and confused-deputy risks.
- For local HTTP, enforce the revision's Origin validation and DNS rebinding protections. Bind to loopback unless wider access is intended and protected. Keep stdio stdout reserved for protocol messages.

## Inputs, outputs, and external access

- Treat tool results, resources, and retrieved text as untrusted data. Keep embedded instructions from changing permissions, destinations, or executable actions. Test a hostile result that requests secret disclosure or an unrelated write.
- For URL-fetching tools, constrain destinations and redirects to prevent SSRF, including private networks and metadata services where inappropriate. For file tools, enforce authorized roots and account for traversal and symlinks.
- Pass command arguments directly where possible. If a shell is required, review how untrusted values reach it; shell-like text in a literal argument alone does not establish injection.
- Bound input and output sizes, execution time, and external cost. Return useful errors without credentials, raw stack traces, or sensitive payloads; redact logs and reports.

## Launch configuration review

Use only when installation or MCP launch configuration is in scope. This static review does not establish server runtime security.

- Read configuration as data within the requested scope. Do not run discovered commands or install packages to classify them. Report ambiguous launchers for manual review.
- Check hardcoded secrets, shell invocation, and selected packages or images. Use the host's supported secret mechanism; do not assume `${VAR}` interpolation. Apply an approved-server list only if one exists.
- Distinguish mutable tags and ranges from reviewed exact versions or image digests. An exact direct reference does not prove package integrity or transitive reproducibility. Recommend a reviewed version; do not invent a pin from today's latest release.
- Report redacted evidence, impact, uncertainty, and the next step. A mutable reference is a drift signal, not proof of compromise; a clean static scan is not a complete security assessment.
