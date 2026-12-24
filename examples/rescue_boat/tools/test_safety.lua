-- Safety verifier: radar_decoder→lookout pipeline via loadfile(path,'t',env).
-- Usage: lua tools/test_safety.lua
local fail, pass = 0, 0
local function check(ok, msg) if ok then pass=pass+1 else io.write("FAIL: "..msg.."\n") fail=fail+1 end end
local ROOT = arg and arg[0] and arg[0]:match("^(.+/)") or ""
local function chip_env()
  local n, b = {}, {}
  return {input={getNumber=function(c)return n[c]end,getBool=function(c)return b[c]or false end},
          output={setNumber=function(c,v)n[c]=v end,setBool=function(c,v)b[c]=v or false end},
          property={getNumber=function()return nil end},math=math,string=string,table=table,
          _setn=function(t)for k,v in pairs(t)do n[k]=v end end,
          _setb=function(t)for k,v in pairs(t)do b[k]=v end end,_getn=n,_getb=b}
end
local function load_chip(file, env)
  local fn, err = loadfile(ROOT.."../lua/"..file, "t", env)
  assert(fn, "loadfile "..file..": "..(err or "")); fn(); assert(env.onTick, file..": no onTick"); return env
end
local function caution(d) return d<=65 and 1 or d<300 and 1-(d-65)/(300-65) or 0 end

-- radar_decoder
do local r=load_chip("radar_decoder.lua",chip_env())
  r._setb{[32]=true,[1]=true};r._setn{[1]=80,[2]=0};r.onTick()
  check(r._getn[1]==80 and r._getb[1]==true,"radar: active 80m fwd") end
do local r=load_chip("radar_decoder.lua",chip_env())
  r._setb{[32]=true,[1]=true};r._setn{[1]=30,[2]=0.2};r.onTick()
  check(r._getb[1]==false,"radar: off-axis 30m rejected") end
do local r=load_chip("radar_decoder.lua",chip_env())
  r._setb{[32]=false,[1]=true};r._setn{[1]=50,[2]=0};r.onTick()
  check(r._getb[1]==false,"radar: inactive32 gates false") end
do local r=load_chip("radar_decoder.lua",chip_env())
  r._setb{[32]=true,[1]=true,[2]=true,[3]=true}
  r._setn{[1]=200,[2]=0,[5]=80,[6]=0.01,[9]=50,[10]=0.1};r.onTick()
  check(r._getn[1]==80,"radar: active8 80m closest fwd") end

-- lookout: 65m stop, proportional, sonar, dropout, inactive, false bool
do local l=load_chip("lookout.lua",chip_env())
  l._setb{[3]=true,[1]=true};l._setn{[1]=65};l.onTick()
  check(l._getn[1]==1,"lookout: 65m hard stop") end
do local l=load_chip("lookout.lua",chip_env())
  l._setb{[3]=true,[1]=true};l._setn{[1]=150};local e=caution(150);l.onTick()
  check(math.abs(l._getn[1]-e)<0.01,string.format("lookout: 150m caution %.2f",e)) end
do local l=load_chip("lookout.lua",chip_env())
  l._setb{[3]=true,[2]=true};l._setn{[2]=40};l.onTick()
  check(l._getn[1]==1,"lookout: sonar bool2 40m stop") end
do local l=load_chip("lookout.lua",chip_env())
  l._setb{[3]=true,[2]=true};l._setn{[2]=150};local e=caution(150);l.onTick()
  check(math.abs(l._getn[1]-e)<0.01,string.format("lookout: sonar 150m caution %.2f",e)) end
do local l=load_chip("lookout.lua",chip_env())
  l._setb{[3]=false};l.onTick()
  check(l._getn[1]==0 and l._getb[1]==false and l._getb[2]==false,"lookout: inactive resets") end
do local l=load_chip("lookout.lua",chip_env())
  l._setb{[3]=true,[1]=true};l._setn{[1]=50};l.onTick();check(l._getn[1]==1,"dropout: tick1")
  l._setb{[1]=false};l._setn{[1]=nil};l.onTick();check(l._getn[1]>0,"dropout: tick2 hold") end
do local l=load_chip("lookout.lua",chip_env())
  l._setb{[3]=true};l._setn{[1]=50};l.onTick()
  check(l._getn[1]==0,"lookout: false radar bool ignored") end

-- Pipeline: radar_decoder→lookout
do local r=load_chip("radar_decoder.lua",chip_env());local l=load_chip("lookout.lua",chip_env())
  r._setb{[32]=true,[1]=true};r._setn{[1]=80,[2]=0};r.onTick()
  l._setb{[3]=true,[1]=r._getb[1]};l._setn{[1]=r._getn[1]};l.onTick()
  local e=caution(80)
  check(math.abs(l._getn[1]-e)<0.01,string.format("pipeline: 80m hazard=%.2f",e)) end
do local r=load_chip("radar_decoder.lua",chip_env());local l=load_chip("lookout.lua",chip_env())
  r._setb{[32]=true,[1]=true};r._setn{[1]=150,[2]=0};r.onTick()
  l._setb{[3]=true,[1]=r._getb[1]};l._setn{[1]=r._getn[1]};l.onTick()
  local e=caution(150)
  check(math.abs(l._getn[1]-e)<0.01,string.format("pipeline: 150m caution %.2f",e)) end
do local r=load_chip("radar_decoder.lua",chip_env());local l=load_chip("lookout.lua",chip_env())
  r._setb{[32]=true,[1]=true};r._setn{[1]=40,[2]=0.2};r.onTick()
  l._setb{[3]=true,[1]=r._getb[1]};l._setn{[1]=r._getn[1]};l.onTick()
  check(l._getn[1]==0,"pipeline: off-axis 40m hazard=0") end
do local r=load_chip("radar_decoder.lua",chip_env());local l=load_chip("lookout.lua",chip_env())
  r._setb{[32]=false,[1]=true};r._setn{[1]=50,[2]=0};r.onTick()
  l._setb{[3]=true,[1]=r._getb[1]};l._setn{[1]=r._getn[1]};l.onTick()
  check(l._getn[1]==0,"pipeline: inactive32 no hazard") end

io.write(string.format("\n=== Results: %d pass, %d fail ===\n",pass,fail))
os.exit(fail>0 and 1 or 0)