# Remote client decisions

The starting tree contained a readme and an icon. The nearby OpenAir SDK models
device capabilities, and its plugin approval receipt applies to an exact
installed package. Neither an OpenAir pairing nor a file transfer grant gives a
device permission to read coding history or run agents. Do not reuse those
grants, inject a shell command into a device adapter, or copy its identity.

- Keep one authoritative store on the computer. Duplicating the database or
  runner on a phone would couple schema changes and provider credentials to the
  mobile release. The gateway calls the same store as the desktop. The phone
  keeps the last fetched view and in-memory drafts.
- Keep the listener on loopback. An existing private HTTPS tunnel handles LAN
  and WAN access. Reject client redirects and keep the bearer key out of URLs,
  project files, logs and provider environments.
- Separate inspection from control. Reading a workspace must not accidentally
  enable spending provider credits. The computer opts into control at launch.
  There is no API for adding a directory, executing a shell command, changing
  a provider definition or installing a plugin.
- Long runs can outlive a wireless connection. A request starts one bounded
  job. The client reads its status and can cancel it independently. Refresh
  after a failed write before retrying. Never automatically replay a send.
- The phone shares Rune and the Omarchy mark with the desktop. Its Rust
  client consumes the versioned HTTP interface and decodes only the fields
  its screens use. Storage, provider processes and access to the host file
  system stay on the computer. Each view requests one operation at a time
  on a worker and preserves drafts until the gateway confirms a send.
