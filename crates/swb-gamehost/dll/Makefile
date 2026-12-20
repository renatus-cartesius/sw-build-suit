# Builds the agent DLL that stands in for steam_api64.dll inside server64.exe.
# Needs the MinGW-w64 cross compiler (Arch: mingw-w64-gcc).
CC ?= x86_64-w64-mingw32-gcc
OUT ?= ../../../out/gamehost

$(OUT)/steam_api64.dll: agent.c steam_api64.def
	mkdir -p $(OUT)
	x86_64-w64-mingw32-gcc -O2 -Wall -Wextra -shared -static-libgcc -o $@ agent.c steam_api64.def -lws2_32

.PHONY: clean
clean:
	rm -f $(OUT)/steam_api64.dll
