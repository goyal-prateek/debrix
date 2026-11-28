# Security

Please report vulnerabilities privately to **gprateek015@gmail.com** with the subject “Debrix security”. Include the affected version, reproduction steps, and expected impact. Do not include live credentials or private trace data. Please allow time for investigation before publishing details.

Security fixes target the latest source on the default branch. Historical binaries are not guaranteed to receive updates.

Debrix is a local developer tool. Its OTLP and MCP listeners bind to loopback and accept trusted local clients without account authentication. Do not proxy or expose them to a network. A local client with MCP access can read or mutate debugger data; review which IDEs and agents you connect.

Trace capture and exports can include sensitive prompts, responses, and tool arguments. Inspect and redact evidence before sharing it. Never submit a production database or payload store in a public issue.
