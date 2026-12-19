# Security

`swb serve` is a development server. It has **no authentication**: anyone who can reach its port
can create projects, upload and build files, start simulations (which run Lua from the vehicles)
and download files from the folder given to `--downloads`. Run it on a machine and a network you
trust. The Docker compose file publishes it only on the address in `.env` (`SWB_BIND`), which is
what limits who can connect; do not publish it on the internet.

The server never reads or writes host paths outside its database, downloads and telemetry
folders. Simulations are time-limited (an hour of game time). Lua in microcontrollers runs in a
sandbox with the game's API only.

To report a vulnerability, open a private security advisory on the repository or contact the
maintainers; please do not file public issues for exploitable problems.
