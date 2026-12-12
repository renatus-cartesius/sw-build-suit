"""stormsim: a small offline simulator for debugging Stormworks vehicles.

It loads the vehicle XML saved by the game, wires up its logic using the
game's own part definitions, runs microcontroller Lua in a real Lua runtime,
and simulates the vehicle as one rigid body with calibrated fan physics.
"""
