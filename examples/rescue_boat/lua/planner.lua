-- tools/build_chart.py
G,S,F,B,A=input.getNumber,output.setNumber,math.floor,input.getBool,math.abs
X0,Y0,W,H,C=-25500,-10500,160,120,100
M="#~k~h%~h%~h%m%w%m%w%~h%~h%~h%~h%~h%~h%~h%~C'C%~B)?(~B)<+~C'<)$%~`''%~^((%~]()%~[(*%~Z(+%~Y(,%v'](-%v'[(.%v'Z(/%v&Z(0%~T(1%~S(2%~R(3%~R'4%~Q'5%~P'6%0&p'I'7%/'o)H&8%/'o)H%9%/'p'H&9%~N&9%~N%:%~N%:%~N%:%~N%:%~N%:%~N%:%~N%:%~N%:%~N%:%~N%:%~N%:%~N%:%~N%:%~N%:%`+e%:%_-d%:%^.d%:%[/e%:%V3f%:%U4f%:%R6g%:%Q6h%:%Q4j%:%P7h%:%P8g%:%O5$&f&:%O5$'e&:%O5%&e%;%O5i&;%O4i';%O5h&<%O5g'<%P4f'=%P4$&a'>%Q7^)?%S6F'3*@%T,$+F(2)A%T3H(1)B%W0H'2)B%^*%%V*B%`,U)D%b,Q)F%b,P)G%b.L)I%e-H*J%f/$'>*L%f57.N%k1((+-P%lIS%l(%@U%m&&''0^%m%w%m%w%m%w%m%w%m%w%m%w%m%w%m%w%m%w%m%w%m%n('%m%m+%%m%m/l&m/l&m/l%n/k&n/j'n/i'o/h'p/g'q/g's&%(f'|%e'}%&%_'~#%&%_&~$%&%_%~%%&%^&~%%c&~%%c%~&~k"
z,R,K={},{},{}
n,f=0,1
for i=1,#M do
local v=M:byte(i)-35
if v>56 then v=v-1 end
for _=1,v do z[n]=f n=n+1 end
if v<90 then f=not f and 1 end
end
function cl(x,y)
local i,j=F((x-X0)/C),F((y-Y0)/C)
return(i<0 or i>=W)and-1 or j*W+i
end
function ct(n)
return{X0+(n%W+.5)*C,Y0+(F(n/W)+.5)*C}
end
function D(a,b,c,d)return((c-a)^2+(d-b)^2)^.5 end
function o(n)return z[n]and not K[n]end
function ok(x,y,X,Y)
local n=F(D(x,y,X,Y)/25)+1
for i=0,n do
if not o(cl(x+(X-x)*i/n,y+(Y-y)*i/n))then return end
end
return 1
end
function le(r)
local u,v,m=x,y,0
for _,c in ipairs(r)do m=m+D(u,v,c[1],c[2])u,v=c[1],c[2]end
return m
end
function sn(x,y)
local b,d=cl(x,y),1e9
if z[b]then return b end
b=nil
for a=-4,4 do for e=-4,4 do
local n=cl(x+a*C,y+e*C)
if z[n]then
local p=ct(n)
local q=D(x,y,p[1],p[2])
if q<d then b,d=n,q end
end
end end
return b
end
function hp(h,e)
local i=#h+1
while i>1 and h[F(i/2)][1]>e[1]do h[i]=h[F(i/2)]i=F(i/2)end
h[i]=e
end
function hq(h)
local r,l=h[1],table.remove(h)
local n,i=#h,1
if n>0 then
while 2*i<=n do
local c=2*i
if c<n and h[c+1][1]<h[c][1]then c=c+1 end
if h[c][1]>=l[1]then break end
h[i]=h[c]i=c
end
h[i]=l
end
return r
end
function jb(s,t,k)
return{s=s,t=t,k=k or{},g={[s]=0},w={},h={{0,s,0}}}
end
function st(J)
local g,w,h,t=J.g,J.w,J.h,J.t
K=J.k
for _=1,400 do
local e=hq(h)
if not e then return 1 end
local i=e[2]
if i==t then return 1 end
if e[3]<=g[i]then
for a=-1,1 do for b=-W,W,W do
local j=i+a+b
local d=g[i]+(a*b==0 and 1 or 1.4142)
if j~=i and o(j)and(a*b==0 or o(i+a)and o(i+b))and(not g[j]or d<g[j])then
local u,v=A(j%W-t%W),A(F(j/W)-F(t/W))
g[j],w[j]=d,i
hp(h,{d+u+v-.5858*math.min(u,v),j,d})
end
end end
end
end
end
function rt(J)
local t,P,r,i=J.t,{},{},1
K=J.k
if J.s~=t and not J.w[t]then return{}end
while t do table.insert(P,1,ct(t))t=J.w[t]end
local u,v=x,y
if not z[cl(x,y)]then r[1]=P[1]u,v=P[1][1],P[1][2]end
if z[cl(X,Y)]then P[#P]={X,Y}end
while i<#P do
local j=i+1
while j<#P and ok(u,v,P[j+1][1],P[j+1][2])do j=j+1 end
r[#r+1]=P[j]u,v=P[j][1],P[j][2]i=j
end
if not z[cl(X,Y)]then r[#r+1]={X,Y}end
i=#r-1
while i>0 do
local p=r[i-1]or{x,y}
if(i>1 or z[cl(x,y)])and ok(p[1],p[2],r[i+1][1],r[i+1][2])then table.remove(r,i)end
i=i-1
end
return r
end
function wl(r)
local a,b,L,m,p=X-x,Y-y,D(x,y,X,Y)+1,0
for _,c in ipairs(r)do
local d=((c[1]-x)*b-(c[2]-y)*a)/L
if A(d)>A(m)and(c[1]~=X or c[2]~=Y)then m,p=d,c end
end
local k={}
if p then
local u,v=b/L*(m>0 and 1 or-1),-a/L*(m>0 and 1 or-1)
for e=-1,1,2 do
for i=0,900 do
local n=cl(p[1]+u*e*i*25,p[2]+v*e*i*25)
if n<0 or e<0 and not z[n]then break end
if n~=Q.s and n~=Q.t then k[n]=1 end
end
end
end
return k
end
function onTick()
x,y,X,Y=G(1),G(2),G(4),G(5)
if not B(1)or X~=lx or Y~=ly then R,Q={}end
lx,ly=X,Y
if B(1)and not R[1]and not Q then
local s,t=sn(x,y),sn(X,Y)
if s and t then Q=jb(s,t)else R={{},{}}end
end
if Q and st(Q)then
local r=rt(Q)
if R[1]then R[2],Q=le(r)<2*le(R[1])and r or{}
else
R[1]=r
if#r>1 then Q=jb(Q.s,Q.t,wl(r))else R[2],Q={}end
end
end
local j=G(11)
local r=R[j]
if r and#r>1 and D(x,y,r[1][1],r[1][2])<40 then table.remove(r,1)end
for j=1,2 do
local r,n=R[j]or{},j*13-10
S(n,Q and-1 or#r)S(n+1,le(r))
for i=1,5 do
local c=r[i]or{0,0}
S(n+2*i,c[1])S(n+2*i+1,c[2])
end
end
S(29,x)S(30,y)S(31,X)S(32,Y)
end
