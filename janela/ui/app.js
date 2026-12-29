"use strict";
const BUTTONS = [
  ["esquerdo","Clique esquerdo","btn-left"],["direito","Clique direito","btn-right"],["meio","Clique da roda","btn-wheel"],
  ["roda_esquerda","Roda à esquerda",null],["roda_direita","Roda à direita",null],
  ["G4","G4","btn-g4"],["G5","G5","btn-g5"],["G6","G6","btn-g6"],["G7","G7","btn-g7"],["G8","G8","btn-g8"],["G9","G9","btn-g9"]];
const SHORT = {esquerdo:"Esquerdo",direito:"Direito",meio:"Roda (clique)",roda_esquerda:"Roda ◂",roda_direita:"Roda ▸"};
const NORMAL = {direito:"Clique direito",meio:"Clique do meio",roda_esquerda:"Rolagem lateral",roda_direita:"Rolagem lateral",G4:"Voltar",G5:"Avançar"};
const MODES = {uma_vez:"Uma vez por clique",segurando:"Repetir enquanto segura",alternar:"Um clique liga, outro desliga"};
// Tecla física do navegador para o nome usado pelo Linux.
const KEYS = {Escape:"ESC",Minus:"MINUS",Equal:"EQUAL",Backspace:"BACKSPACE",Tab:"TAB",BracketLeft:"LEFTBRACE",BracketRight:"RIGHTBRACE",
Enter:"ENTER",ControlLeft:"LEFTCTRL",ControlRight:"RIGHTCTRL",ShiftLeft:"LEFTSHIFT",ShiftRight:"RIGHTSHIFT",AltLeft:"LEFTALT",AltRight:"RIGHTALT",
MetaLeft:"LEFTMETA",MetaRight:"RIGHTMETA",OSLeft:"LEFTMETA",OSRight:"RIGHTMETA",ContextMenu:"COMPOSE",Semicolon:"SEMICOLON",Quote:"APOSTROPHE",Backquote:"GRAVE",
Backslash:"BACKSLASH",Comma:"COMMA",Period:"DOT",Slash:"SLASH",IntlBackslash:"102ND",IntlRo:"RO",Space:"SPACE",CapsLock:"CAPSLOCK",
NumLock:"NUMLOCK",ScrollLock:"SCROLLLOCK",PrintScreen:"SYSRQ",Pause:"PAUSE",Insert:"INSERT",Delete:"DELETE",Home:"HOME",End:"END",
PageUp:"PAGEUP",PageDown:"PAGEDOWN",ArrowUp:"UP",ArrowDown:"DOWN",ArrowLeft:"LEFT",ArrowRight:"RIGHT",
NumpadAdd:"KPPLUS",NumpadSubtract:"KPMINUS",NumpadMultiply:"KPASTERISK",NumpadDivide:"KPSLASH",NumpadDecimal:"KPDOT",NumpadComma:"KPCOMMA",NumpadEnter:"KPENTER",
AudioVolumeUp:"VOLUMEUP",AudioVolumeDown:"VOLUMEDOWN",AudioVolumeMute:"MUTE",MediaPlayPause:"PLAYPAUSE",MediaTrackNext:"NEXTSONG",MediaTrackPrevious:"PREVIOUSSONG",MediaStop:"STOPCD"};
const LABEL = {LEFTCTRL:"Ctrl",RIGHTCTRL:"Ctrl direito",LEFTSHIFT:"Shift",RIGHTSHIFT:"Shift direito",LEFTALT:"Alt",RIGHTALT:"AltGr",LEFTMETA:"Super",RIGHTMETA:"Super direito",
SPACE:"Espaço",ENTER:"Enter",ESC:"Esc",BACKSPACE:"Backspace",TAB:"Tab",UP:"Seta para cima",DOWN:"Seta para baixo",LEFT:"Seta para a esquerda",RIGHT:"Seta para a direita",
DOT:".",COMMA:",",MINUS:"-",EQUAL:"=",SYSRQ:"Print Screen",DELETE:"Delete",HOME:"Home",END:"End",PAGEUP:"Page Up",PAGEDOWN:"Page Down",INSERT:"Insert",CAPSLOCK:"Caps Lock",
VOLUMEUP:"Volume +",VOLUMEDOWN:"Volume -",MUTE:"Mudo",PLAYPAUSE:"Tocar ou pausar",NEXTSONG:"Próxima música",PREVIOUSSONG:"Música anterior",
BTN_LEFT:"Clique esquerdo",BTN_RIGHT:"Clique direito",BTN_MIDDLE:"Clique do meio"};
function linuxKey(code){
  let m;
  if ((m=/^Key([A-Z])$/.exec(code)) || (m=/^Digit(\d)$/.exec(code)) || (m=/^(F\d+)$/.exec(code))) return m[1];
  if ((m=/^Numpad(\d)$/.exec(code))) return "KP"+m[1];
  return KEYS[code] || null;
}
const keyLabel = k => k.split("+").map(x=>LABEL[x.trim()]||x.trim()).join(" + ");

let cfg=null, st={ligado:false}, prof=0, sel="G4", mode="botoes", view="lado", capture=null, saveTimer=0, dirty=false;
const $ = id => document.getElementById(id);
const P = () => cfg.perfil[prof];
const send = m => window.ipc.postMessage(JSON.stringify(m));
// Todo texto entra por textContent, nunca como HTML.
function el(tag, props={}, ...kids){
  const e=document.createElement(tag);
  for (const [k,v] of Object.entries(props)){
    if (k.startsWith("on")) e.addEventListener(k.slice(2),v);
    else if (k==="class") e.className=v;
    else if (k in e) e[k]=v; else e.setAttribute(k,v);
  }
  e.append(...kids.filter(k=>k!=null)); return e;
}
const field=(name,input)=>el("label",{class:"field"},el("span",{},name),input);
const options=(map,value,on)=>{const s=el("select",{onchange:e=>on(e.target.value)},...Object.entries(map).map(([v,t])=>el("option",{value:v},t)));s.value=value;return s;};

function alertBox(text){ $("alert").textContent=text||""; $("alert").hidden=!text; }
// Tecla ou macro ainda vazia fica só na tela: o motor recusaria o arquivo inteiro.
function finished(){
  const c=structuredClone(cfg);
  for (const p of c.perfil) for (const [n,a] of Object.entries(p.botoes)) if (a.tecla==="" || (a.macro && !a.macro.length)) delete p.botoes[n];
  return c;
}
function changed(redraw=true){
  dirty=true; $("save").textContent="Salvando…"; clearTimeout(saveTimer);
  saveTimer=setTimeout(()=>send({cmd:"salvar",config:finished()}),200);
  if (redraw) render();
}
window.fromApp = m => {
  if (m.config){ cfg=m.config; prof=Math.min(prof,cfg.perfil.length-1); render(); }
  if (m.salvo!==undefined){ dirty=false; $("save").textContent=m.salvo?"Salvo":"Não salvo"; alertBox(m.salvo?"":m.erro); }
  else if (m.erro) alertBox(m.erro);
  if (m.estado){ const programs=JSON.stringify(st.programas), was=st.perfil; st=m.estado; header();
    if (cfg && (JSON.stringify(st.programas)!==programs || st.perfil!==was) && !document.activeElement.matches("#profile-box input,#profile-box select")) profiles(); }
};

function describe(name){
  const a=P().botoes[name];
  if (name==="esquerdo") return "Sempre clique";
  if (!a) return NORMAL[name]||"Sem função";
  if (a.tecla!=null) return a.tecla?keyLabel(a.tecla):"Tecla";
  if (a.macro) return "Macro";
  if (a.dpi_temporario) return "DPI "+a.dpi_temporario;
  return {dpi_mais:"DPI +",dpi_menos:"DPI -",proximo_perfil:"Próximo perfil",desligado:"Desligado"}[a.funcao];
}
function header(){
  const s=$("state");
  s.className=!st.ligado?"":st.conectado?"on":"wait";
  s.textContent=!st.ligado?"Motor desligado":st.conectado?`${st.perfil}, DPI ${st.dpi}`:"Esperando o mouse";
  $("power").textContent=st.ligado?"Desligar":"Ligar"; $("power").className=st.ligado?"":"main";
  if (st.aviso && !dirty) alertBox(st.aviso);
}
$("power").addEventListener("click",()=>{ $("power").disabled=true; setTimeout(()=>$("power").disabled=false,1500); alertBox(""); send({cmd:st.ligado?"desligar":"ligar"}); });

function uniqueName(base){ let n=base,i=2; while(cfg.perfil.some(p=>p.nome===n)) n=`${base} ${i++}`; return n; }
function profiles(){
  $("profiles").replaceChildren(...cfg.perfil.map((p,i)=>el("button",{type:"button",class:i===prof?"sel":"",onclick:()=>{prof=i;stopCapture();render();}},
    el("span",{},p.nome), st.ligado&&st.perfil===p.nome?el("span",{class:"now"},"ativo"):null)));
  const p=P(), programs=p.programas||[];
  const known=(st.programas||[]).filter(c=>!programs.some(x=>x.toLowerCase()===c.toLowerCase()));
  const setPrograms=list=>{p.programas=list;changed();};
  const nameInput=el("input",{value:p.nome,maxLength:40,onchange:e=>{const v=e.target.value.trim(); if(v&&v!==p.nome) p.nome=uniqueName(v); changed();}});
  $("profile-box").replaceChildren(field("Nome",nameInput),
    el("span",{class:"label"},"Ativar quando abrir"),
    ...programs.map(c=>el("div",{class:"tag"},el("span",{},c),el("button",{type:"button",class:"quiet",ariaLabel:"Remover "+c,onclick:()=>setPrograms(programs.filter(x=>x!==c))},"×"))),
    known.length?field("",options({"":"Programas recentes…",...Object.fromEntries(known.map(c=>[c,c]))},"",v=>v&&setPrograms([...programs,v])))
      :el("p",{class:"note"},st.ligado?"Abra o jogo ou programa uma vez para ele aparecer aqui.":"Ligue o motor para ver os programas abertos."),
    el("div",{class:"row"},
      el("button",{type:"button",onclick:()=>{const c=structuredClone(p);c.nome=uniqueName(p.nome+" cópia");delete c.programas;cfg.perfil.push(c);prof=cfg.perfil.length-1;changed();}},"Duplicar"),
      confirmButton("Excluir","Excluir mesmo?",cfg.perfil.length<2,()=>{cfg.perfil.splice(prof,1);prof=Math.max(0,prof-1);changed();})));
}
function confirmButton(text,again,disabled,action){
  let armed=false;
  return el("button",{type:"button",disabled,onclick:e=>{ if(armed) return action(); armed=true; e.target.textContent=again; setTimeout(()=>{armed=false;e.target.textContent=text;},2500);}},text);
}
$("new-profile").addEventListener("click",()=>{ cfg.perfil.push({nome:uniqueName("Novo perfil"),dpi:[400,800,1200,2400,3200],dpi_inicial:1200,botoes:{G9:{funcao:"proximo_perfil"}}}); prof=cfg.perfil.length-1; stopCapture(); changed(); });

function tabs(host,items,value,on){ host.replaceChildren(...items.map(([v,t])=>el("button",{type:"button",class:v===value?"sel":"",onclick:()=>on(v)},t))); }
function pick(name){ stopCapture(); sel=name; mode="botoes"; render(); }
let drawn="";
function stage(){
  tabs($("modes"),[["botoes","Botões"],["dpi","DPI"],["luzes","Luzes"]],mode,v=>{stopCapture();mode=v;render();});
  tabs($("views"),[["lado","Lado do polegar"],["topo","De cima"]],view,v=>{view=v;render();});
  if (drawn!==view){ $("drawing").innerHTML=view==="topo"?SVG_TOPO:SVG_LADO; drawn=view;
    for (const [name,label,id] of BUTTONS){ const s=id&&$(id); if(!s) continue; s.classList.add("hot"); s.dataset.b=name;
      const t=document.createElementNS("http://www.w3.org/2000/svg","title"); t.textContent=label; s.append(t); s.addEventListener("click",()=>pick(name)); } }
  document.querySelectorAll(".hot").forEach(s=>s.classList.toggle("sel",mode==="botoes"&&(s.dataset.b===sel||(s.dataset.b==="meio"&&sel.startsWith("roda")))));
  const l=(P().luzes||{}).logo, led=$("led-logo"); if (led) led.style.fill=!l?"":l.efeito==="desligada"?"#3a3f47":l.efeito==="ciclo"?"#b06cff":l.cor;
  $("chips").replaceChildren(...BUTTONS.map(([n,label])=>el("button",{type:"button",class:mode==="botoes"&&n===sel?"sel":"",onclick:()=>pick(n),title:label},SHORT[n]||label,el("small",{},describe(n)))));
}

const kind=a=>!a?"normal":a.tecla!=null?"tecla":a.macro?"macro":a.dpi_temporario?"dpi_temporario":a.funcao;
const fresh={normal:()=>undefined,tecla:()=>({tecla:""}),macro:()=>({macro:[],modo:"uma_vez",intervalo_ms:50}),dpi_temporario:()=>({dpi_temporario:400})};
function buttonPanel(){
  const label=BUTTONS.find(b=>b[0]===sel)[1];
  const head=[el("h3",{},label)];
  if (sel==="esquerdo") return [...head,el("p",{class:"sub"},"O clique esquerdo é fixo, para você nunca ficar sem ele.")];
  const a=P().botoes[sel], k=kind(a);
  const set=v=>{ if(v===undefined) delete P().botoes[sel]; else P().botoes[sel]=v; };
  const type=options({normal:NORMAL[sel]?`Normal (${NORMAL[sel].toLowerCase()})`:"Sem função",tecla:"Tecla ou atalho",macro:"Macro",dpi_mais:"Aumentar DPI",dpi_menos:"Diminuir DPI",dpi_temporario:"DPI enquanto segura",proximo_perfil:"Próximo perfil",...(NORMAL[sel]?{desligado:"Desligado"}:{})},k,
    v=>{stopCapture(); set(fresh[v]?fresh[v]():{funcao:v}); if(v==="tecla"||(v==="macro")) render(); else changed();});
  const out=[...head,el("p",{class:"sub"},`Perfil ${P().nome}`),field("O que este botão faz",type)];
  if (k==="tecla") out.push(keyEditor(a));
  if (k==="macro") out.push(...macroEditor(a));
  if (k==="dpi_temporario") out.push(field("DPI",dpiInput(a.dpi_temporario,v=>{a.dpi_temporario=v;changed();})));
  return out;
}
function dpiInput(value,on){ return el("input",{type:"number",min:100,max:25600,step:50,value,onchange:e=>{ const v=Math.round(Math.min(25600,Math.max(100,+e.target.value||800))/50)*50; e.target.value=v; on(v);} }); }

function keyEditor(a){
  const live=capture&&capture.type==="key";
  return el("div",{},el("button",{type:"button",class:"capture"+(live?" live":""),onclick:()=>{ if(live) stopCapture(); else capture={type:"key",down:[],target:a}; render(); }},
    live?(capture.down.length?keyLabel(capture.down.join("+")):"Aperte a tecla ou o atalho"):a.tecla?keyLabel(a.tecla):"Clique para definir"),
    el("p",{class:"note"},"A tecla fica apertada enquanto você segurar o botão. Atalhos que o sistema usa, como os do Super, podem não chegar aqui."));
}

function parseStep(s){ const i=s.indexOf(" "); return [s.slice(0,i),s.slice(i+1)]; }
function macroEditor(a){
  const live=capture&&capture.type==="macro", steps=a.macro;
  const move=(i,d)=>{const j=i+d; if(j<0||j>=steps.length)return; [steps[i],steps[j]]=[steps[j],steps[i]]; changed();};
  const list=el("ul",{class:"steps"},...(steps.length?steps.map((s,i)=>{ const [v,x]=parseStep(s);
    return el("li",{},
      v==="esperar"?el("span",{class:"what"},"Esperar "):el("span",{class:"what"},{apertar:"↓ ",soltar:"↑ ",tecla:"↓↑ "}[v]+keyLabel(x)),
      v==="esperar"?el("input",{type:"number",min:0,max:600000,value:x,ariaLabel:"Milissegundos",onchange:e=>{steps[i]="esperar "+Math.max(0,Math.min(600000,Math.round(+e.target.value||0)));changed();}}):null,
      v==="esperar"?"ms":null,
      el("button",{type:"button",class:"quiet",ariaLabel:"Subir",onclick:()=>move(i,-1)},"▲"),
      el("button",{type:"button",class:"quiet",ariaLabel:"Descer",onclick:()=>move(i,1)},"▼"),
      el("button",{type:"button",class:"quiet",ariaLabel:"Apagar passo",onclick:()=>{steps.splice(i,1);changed();}},"×")); }):[el("li",{class:"empty"},live?"Digite a sequência…":"Nenhum passo ainda. Clique em Gravar e digite.")]));
  if (live) requestAnimationFrame(()=>{list.scrollTop=list.scrollHeight;});
  const delays=steps.some(s=>s.startsWith("esperar "));
  return [
    el("div",{class:"row"},
      el("button",{type:"button",class:live?"":"rec",onclick:()=>{ if(live){stopCapture();render();} else {capture={type:"macro",target:a,last:0,down:new Set()};render();} }},live?"Parar gravação":steps.length?"Continuar gravando":"Gravar"),
      el("button",{type:"button",disabled:!steps.length||live,onclick:()=>{a.macro=[];changed();}},"Limpar")),
    list,
    el("div",{class:"row"},
      options({"":"Adicionar…",espera:"Espera de 50 ms",BTN_LEFT:"Clique esquerdo",BTN_RIGHT:"Clique direito",BTN_MIDDLE:"Clique do meio"},"",v=>{ if(!v)return; steps.push(v==="espera"?"esperar 50":"tecla "+v); changed(); }),
      delays?el("button",{type:"button",onclick:()=>{a.macro=steps.map(s=>s.startsWith("esperar ")?"esperar 30":s);changed();}},"Igualar esperas em 30 ms"):null),
    el("div",{style:"height:14px"}),
    field("Como executar",options(MODES,a.modo||"uma_vez",v=>{a.modo=v;changed();})),
    (a.modo||"uma_vez")!=="uma_vez"?field("Pausa entre repetições (ms)",el("input",{type:"number",min:5,max:600000,value:a.intervalo_ms??50,onchange:e=>{a.intervalo_ms=Math.max(5,Math.round(+e.target.value||50));changed();}})):null
  ].filter(Boolean);
}
function stopCapture(){
  if (!capture) return; const c=capture; capture=null;
  if (c.type==="macro"){ for (const k of c.down) c.target.macro.push("soltar "+k); if (c.touched) changed(false); }
}
addEventListener("keydown",e=>{
  if (!capture) return; e.preventDefault(); e.stopPropagation(); if (e.repeat) return;
  const k=linuxKey(e.code); if(!k){ alertBox("Esta tecla não é reconhecida: "+(e.code||e.key)); return; }
  if (capture.type==="key"){ if(!capture.down.includes(k)) capture.down.push(k); render(); }
  else if (!capture.down.has(k)){ recordDelay(); capture.down.add(k); capture.target.macro.push("apertar "+k); capture.touched=true; render(); }
},true);
addEventListener("keyup",e=>{
  if (!capture) return; e.preventDefault(); e.stopPropagation(); const k=linuxKey(e.code); if(!k) return;
  if (capture.type==="key"){ if(capture.down.length){ capture.target.tecla=capture.down.join("+"); capture=null; changed(); } }
  else if (capture.down.delete(k)){ recordDelay(); capture.target.macro.push("soltar "+k); render(); }
},true);
// Perder o foco no meio da gravação deixaria teclas sem soltar.
addEventListener("blur",()=>{ if(capture){ stopCapture(); render(); } });
function recordDelay(){ const now=performance.now(); if (capture.last){ const d=Math.round(now-capture.last); if(d>0) capture.target.macro.push("esperar "+d); } capture.last=now; }

function dpiPanel(){
  const p=P();
  return [el("h3",{},"DPI"),el("p",{class:"sub"},"Os botões de DPI percorrem esta lista. O marcado é o inicial do perfil."),
    el("ul",{class:"steps dpi"},...p.dpi.map((d,i)=>el("li",{},
      el("input",{type:"radio",name:"dpi",style:"flex:none;width:auto",checked:d===p.dpi_inicial,ariaLabel:"Inicial",onchange:()=>{p.dpi_inicial=d;changed();}}),
      dpiInput(d,v=>{ if(p.dpi.some((x,j)=>j!==i&&x===v)){ alertBox(`O DPI ${v} já está na lista.`); render(); return; } if(p.dpi_inicial===d)p.dpi_inicial=v; p.dpi[i]=v; p.dpi.sort((a,b)=>a-b); alertBox(""); changed(); }),
      el("button",{type:"button",class:"quiet",disabled:p.dpi.length<2,ariaLabel:"Remover",onclick:()=>{p.dpi.splice(i,1); if(!p.dpi.includes(p.dpi_inicial))p.dpi_inicial=p.dpi[0]; changed();}},"×")))),
    el("button",{type:"button",disabled:p.dpi.length>=8,onclick:()=>{ let v=Math.min(25600,p.dpi[p.dpi.length-1]+400); while(p.dpi.includes(v)) v-=50; p.dpi.push(v); p.dpi.sort((a,b)=>a-b); changed(); }},"+ Adicionar")];
}
function lightsPanel(){
  const p=P(), l=p.luzes||(p.luzes={});
  const zone=(id,name)=>{ const z=l[id];
    const out=[el("h2",{style:"margin-top:18px"},name),field("Efeito",options({"":"Como está no mouse",fixa:"Cor fixa",respirar:"Respirar",ciclo:"Ciclo de cores",desligada:"Desligada"},z?z.efeito:"",v=>{ if(!v) delete l[id]; else { l[id]={efeito:v}; if(v==="fixa"||v==="respirar") l[id].cor=(z&&z.cor)||"#19a9e2"; if(v!=="desligada") l[id].brilho=(z&&z.brilho)||100; if(v==="respirar"||v==="ciclo") l[id].periodo_ms=(z&&z.periodo_ms)||5000; } changed(); }))];
    if (z&&z.cor) out.push(field("Cor",el("input",{type:"color",value:z.cor,onchange:e=>{z.cor=e.target.value;changed();}})));
    if (z&&z.brilho) out.push(field(`Brilho: ${z.brilho}%`,el("input",{type:"range",min:5,max:100,step:5,value:z.brilho,onchange:e=>{z.brilho=+e.target.value;changed();}})));
    if (z&&z.periodo_ms) out.push(field(`Duração de cada ciclo: ${z.periodo_ms/1000} s`,el("input",{type:"range",min:1000,max:20000,step:500,value:z.periodo_ms,onchange:e=>{z.periodo_ms=+e.target.value;changed();}})));
    return out; };
  return [el("h3",{},"Luzes"),el("p",{class:"sub"},`Perfil ${p.nome}`),...zone("logo","Logo G"),...zone("dpi","Indicadores de DPI")];
}
function render(){ if(!cfg) return; header(); profiles(); stage(); $("panel").replaceChildren(...(mode==="dpi"?dpiPanel():mode==="luzes"?lightsPanel():buttonPanel())); }

send({cmd:"carregar"}); send({cmd:"estado"}); setInterval(()=>send({cmd:"estado"}),1000);
