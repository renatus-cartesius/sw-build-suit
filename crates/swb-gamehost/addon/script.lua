-- swb harness addon. The swb-gamehost agent runs its Lua requests inside this addon's onTick:
-- it recognises the addon by the call to server.getAddonIndex(), which it detours.
function onTick()
	server.getAddonIndex()
end
