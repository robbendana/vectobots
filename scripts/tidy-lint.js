// scripts/tidy-lint.js <port> : visits every main screen on phone and laptop and lists visible text off the type scale or off the weights 400/600/700 (faces, code, keys excepted). Needs a running seeded demo server (scripts/dev-server.sh then tests/ui-shots.js) and Playwright (NODE_PATH); run it for every new screen. Not yet part of the full run: needs Rob OK.
const port=process.argv[2]||"3142";process.env.E2E_PORT=port;
const path=require("path"),{chromium}=require("playwright");const H=require(path.join(__dirname,"..","tests","e2e","helpers"));
let br;const L={H,async page(size){br=br||await chromium.launch();const ph=size==="ph";return H.newPage(br,ph?"phone":"laptop",{viewport:ph?{width:412,height:915}:{width:1280,height:633},deviceScaleFactor:1});},done:async()=>{if(br)await br.close()}};
const SCALE=[12,13,14,16,18,20,24,30], W=[400,600,700];
(async()=>{const bots=(await H.api("GET","/api/bots")).body;const scout=bots.find(b=>b.name==="Scout").id;
const grp=(await H.api("GET","/api/groups")).body?.[0]?.id,hud=(await H.api("GET","/api/huddles")).body?.[0]?.id,room=(await H.api("GET","/api/rooms")).body?.find(r=>r.status!=="done")?.id;
const out=[];
for(const s of ["ph","lap"]){const p=await L.page(s);
 const scan=async name=>{await H.sleep(900);const r=await p.evaluate(([SCALE,W])=>{const rem=parseFloat(getComputedStyle(document.documentElement).fontSize);const bad={};
  const sc=SCALE.map(x=>x/16);
  document.querySelectorAll("body *").forEach(e=>{if(!e.offsetParent&&getComputedStyle(e).position!=="fixed")return;
   const has=[...e.childNodes].some(n=>n.nodeType===3&&n.textContent.trim());if(!has)return;
   const cs=getComputedStyle(e);if(/mono|courier/i.test(cs.fontFamily)||e.closest("code,pre,kbd,.mface,.face,svg,.bot-face"))return;
   const px=parseFloat(cs.fontSize),r=px/rem;const ok=sc.some(x=>Math.abs(x-r)<.006)||Math.abs(r-1.1875)<.006&&e.closest(".who-btn")||Math.abs(r-1.875)<.006;
   const w=+cs.fontWeight;
   if(!ok||!W.includes(w)){const k=(e.className||e.tagName)+" "+r.toFixed(3)+"rem w"+w;bad[k]=(bad[k]||0)+1;(bad.__t=bad.__t||{})[k]=(e.textContent||"").trim().slice(0,24)}});
  return bad},[SCALE,W]);out.push([s,name,r])};
 const go=async(fn,a)=>{await p.evaluate(fn,a);await H.sleep(900)};
 await H.openApp(p,"view=waiting");await scan("today");
 await go(i=>MB.openBot(i),scout);await scan("chat");
 if(grp){await go(g=>{location.hash=`view=group&id=${g}`},grp);await scan("group")}
 if(hud){await go(h=>{location.hash=`view=huddle&id=${h}`},hud);await scan("huddle")}
 if(room){await go(r=>{location.hash=`view=room&id=${r}`},room);await scan("sprint")}
 await go(()=>MB.openView("make"));await scan("boards");
 await go(()=>MB.openView("library"));await scan("library");
 await go(()=>{location.hash="view=activity"});await scan("costs");
 await go(()=>MB.openView("settings"));
 for(const t of ["you","ai","accounts","notify","may","computer","vault","archived","activity","spend"]){await go(t=>{MB._settingsTab=t;MB.rerenderView()},t);await scan("settings-"+t)}
 await go(()=>MB.openApps());await scan("apps");
 await p.close()}
let n=0;for(const [s,name,r] of out){const t=r.__t||{};delete r.__t;for(const k in r){n++;console.log(`${s} ${name}: ${k} x${r[k]}  e.g. "${t[k]}"`)}}
console.log("TOTAL off-scale/off-weight kinds:",n);await L.done()})();
