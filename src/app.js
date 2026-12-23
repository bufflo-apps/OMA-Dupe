"use strict";
/* ===== Common progress status window (2026-12-23, all Bufflo/OMA apps) =====
   Fixed cute panel: job name, current item, % + bar, done/total count,
   elapsed time. Completion stays with a Close button (auto-hides after 8s);
   errors stay until closed. Unknown total = animated indeterminate bar,
   never a fake %. Background jobs (folder-size calc, auto index refresh)
   never overwrite a foreground job or a completion/error notice. */
const OMAProgress = (() => {
  let box = null, cur = null, bg = null, tick = null, autoHide = null;
  const ko = () => (document.documentElement.lang || "").startsWith("ko");
  const L = () => ko()
    ? { done: "완료 ✔", error: "오류", close: "닫기", elapsed: "경과", working: "작업 중…" }
    : { done: "Done ✔", error: "Error", close: "Close", elapsed: "elapsed", working: "Working…" };
  function ensure() {
    if (box) return box;
    box = document.createElement("div");
    box.className = "oma-prog"; box.hidden = true;
    box.setAttribute("role", "status"); box.setAttribute("aria-live", "polite");
    box.innerHTML = '<div class="oma-prog-head"><span class="oma-prog-title"></span>' +
      '<button type="button" class="oma-prog-close"></button></div>' +
      '<div class="oma-prog-current"></div>' +
      '<div class="oma-prog-bar"><div class="oma-prog-fill"></div></div>' +
      '<div class="oma-prog-meta"></div>';
    box.querySelector(".oma-prog-close").onclick = () => dismiss();
    document.body.appendChild(box);
    return box;
  }
  const fmtElapsed = (ms) => {
    const s = Math.max(0, Math.round(ms / 1000));
    return s < 60 ? s + "s" : Math.floor(s / 60) + ":" + String(s % 60).padStart(2, "0");
  };
  function render() {
    if (!cur) { if (box) box.hidden = true; return; }
    ensure(); box.hidden = false;
    box.className = "oma-prog" + (cur.mode === "done" ? " is-done" : cur.mode === "error" ? " is-error" : "");
    box.querySelector(".oma-prog-title").textContent =
      (cur.mode === "done" ? L().done + " · " : cur.mode === "error" ? L().error + " · " : "") + cur.title;
    box.querySelector(".oma-prog-current").textContent = cur.current || "";
    const fill = box.querySelector(".oma-prog-fill");
    const pct = cur.mode === "done" ? 100
      : (cur.total > 0 && cur.done != null) ? Math.min(100, Math.round(cur.done * 100 / cur.total)) : null;
    fill.className = "oma-prog-fill" + (pct == null && cur.mode === "run" ? " indeterminate" : "");
    fill.style.width = pct == null ? "" : pct + "%";
    const parts = [];
    if (cur.total > 0) parts.push((cur.done || 0) + " / " + cur.total);
    else if (cur.done != null && cur.done > 0) parts.push(String(cur.done));
    if (pct != null && cur.mode === "run") parts.push(pct + "%");
    if (cur.mode === "run") parts.push(L().working);
    parts.push(L().elapsed + " " + fmtElapsed((cur.finishedAt || Date.now()) - cur.startedAt));
    box.querySelector(".oma-prog-meta").textContent = parts.join(" · ");
    const btn = box.querySelector(".oma-prog-close");
    btn.textContent = "✕ " + L().close;
    btn.hidden = cur.mode === "run";
  }
  function armTick() {
    if (tick) return;
    tick = setInterval(() => { if (cur && cur.mode === "run") render(); }, 500);
  }
  function dismiss() {
    cur = null; clearTimeout(autoHide);
    if (bg && bg.mode === "run") { cur = bg; bg = null; }
    render();
  }
  function finish(job, mode, msg) {
    job.mode = mode; job.finishedAt = Date.now();
    if (msg) job.current = String(msg);
    if (mode === "done" && job.total > 0) job.done = job.total;
    if (bg === job) bg = null;
    if (cur === job) {
      render(); clearTimeout(autoHide);
      if (mode === "done") autoHide = setTimeout(dismiss, 8000);
    } else if (!cur) { cur = job; finish(job, mode, msg); }
    // else: a foreground notice is showing; this background result is
    // dropped rather than overwriting it (status bar still has the text).
  }
  function start(title, opts = {}) {
    const job = { title: String(title || ""), current: opts.current || "",
      done: opts.done != null ? opts.done : (opts.total > 0 ? 0 : null),
      total: opts.total || 0, mode: "run", startedAt: Date.now(), finishedAt: 0,
      background: !!opts.background };
    if (job.background && cur) { bg = job; }
    else { cur = job; clearTimeout(autoHide); render(); }
    armTick();
    return {
      update(done, total, current) {
        if (done != null) job.done = done;
        if (total != null) job.total = total;
        if (current != null) job.current = String(current);
        if (cur === job) render();
      },
      setTitle(t2) { job.title = String(t2); if (cur === job) render(); },
      done(msg) { finish(job, "done", msg); },
      error(msg) { finish(job, "error", msg); },
      hide() { if (bg === job) bg = null; if (cur === job) dismiss(); },
    };
  }
  async function wrap(title, fn, opts = {}) {
    const h = start(title, opts);
    try {
      const r = await fn(h);
      h.done(typeof opts.doneMsg === "function" ? opts.doneMsg(r) : opts.doneMsg);
      return r;
    } catch (e) { h.error(String(e)); throw e; }
  }
  return { start, wrap,
    update(d, t2, c) { if (cur && cur.mode === "run") { if (d != null) cur.done = d; if (t2 != null) cur.total = t2; if (c != null) cur.current = String(c); render(); } },
    done(msg) { if (cur) finish(cur, "done", msg); else { const h = start(msg || L().done); h.done(msg); } },
    error(msg) { if (cur) finish(cur, "error", msg); else { const h = start(L().error); h.error(msg); } },
    hide() { dismiss(); },
    isRunning() { return !!(cur && cur.mode === "run"); } };
})();
const invoke = window.__TAURI__?.core?.invoke;
const listen = window.__TAURI__?.event?.listen;
const DEMO = !invoke;

const THEMES = ["black","dark-green","navy","dark-gray","caramel","light-gray","slate","beige-pink","lavender","clean-white"];
const I18N = {
  en: {scan:"▶ Find duplicates",autoSelect:"Auto-select",keepOldest:"Keep oldest",keepNewest:"Keep newest",
    keepShortest:"Keep shortest path",apply:"Apply",clearSel:"Clear selection",trash:"🗑 Move selected to trash",
    moveDestPh:"Move-to folder path",move:"Move selected",folders:"Folders to scan",folderPh:"/home/user/Pictures",
    add:"Add",dropHint:"Drag & drop folders here, or type a path.",includeSub:"Include subfolders",
    mode:"Duplicate rule",modeHash:"Same content (size + SHA-256 hash)",modeName:"Same file name",
    modeSimilar:"Similar photos (planned for a later version)",
    ready:"Add folders, then press “Find duplicates”.",cancel:"Cancel",close:"Close",
    keep:"KEEP",group:"Group",copies:"copies",wasted:"wasted",selected:"selected",
    scanning:"Scanning…",hashing:"Hashing…",trashing:"Moving to trash…",moving:"Moving…",
    done:"Done",failed:"Failed",cancelled:"Cancelled",
    noFolder:"Add at least one folder first.",noSelection:"Nothing is selected.",
    noDest:"Type the move-to folder path first.",
    confirmTrash:"Move the selected files to the trash?",confirmMove:"Move the selected files?",
    summary:(r)=>`Scanned <b>${r.scanned_files}</b> files (${fmtSize(r.scanned_bytes)})<br>`+
      `Duplicate groups <b>${r.groups.length}</b> · extra copies <b>${r.duplicate_files}</b><br>`+
      `Space you can free <b>${fmtSize(r.wasted_bytes)}</b>`,
    statusDone:(r)=>`Found ${r.groups.length} duplicate groups · ${r.duplicate_files} extra copies · ${fmtSize(r.wasted_bytes)} can be freed.`,
    selInfo:(n,bytes)=>n?`${n} file(s) selected · ${fmtSize(bytes)}`:""},
  ko: {scan:"▶ 중복 찾기",autoSelect:"자동 선택",keepOldest:"오래된 것 남기기",keepNewest:"새 것 남기기",
    keepShortest:"짧은 경로 남기기",apply:"적용",clearSel:"선택 해제",trash:"🗑 선택 휴지통으로",
    moveDestPh:"이동할 폴더 경로",move:"선택 이동",folders:"스캔할 폴더",folderPh:"/home/user/Pictures",
    add:"추가",dropHint:"폴더를 끌어다 놓거나 경로를 입력하세요.",includeSub:"하위 폴더 포함",
    mode:"중복 기준",modeHash:"같은 내용 (크기 + SHA-256 해시)",modeName:"같은 파일 이름",
    modeSimilar:"비슷한 사진 찾기 (다음 버전 예정)",
    ready:"폴더를 추가하고 “중복 찾기”를 누르세요.",cancel:"취소",close:"닫기",
    keep:"남김",group:"그룹",copies:"개 복사본",wasted:"낭비",selected:"선택됨",
    scanning:"스캔 중…",hashing:"해시 계산 중…",trashing:"휴지통으로 이동 중…",moving:"이동 중…",
    done:"완료",failed:"실패",cancelled:"취소됨",
    noFolder:"먼저 폴더를 하나 이상 추가하세요.",noSelection:"선택된 파일이 없어요.",
    noDest:"이동할 폴더 경로를 먼저 입력하세요.",
    confirmTrash:"선택한 파일을 휴지통으로 보낼까요?",confirmMove:"선택한 파일을 이동할까요?",
    summary:(r)=>`스캔 <b>${r.scanned_files}</b>개 파일 (${fmtSize(r.scanned_bytes)})<br>`+
      `중복 그룹 <b>${r.groups.length}</b>개 · 여분 복사본 <b>${r.duplicate_files}</b>개<br>`+
      `절약 가능 용량 <b>${fmtSize(r.wasted_bytes)}</b>`,
    statusDone:(r)=>`중복 그룹 ${r.groups.length}개 · 여분 복사본 ${r.duplicate_files}개 · ${fmtSize(r.wasted_bytes)} 절약 가능.`,
    selInfo:(n,bytes)=>n?`${n}개 선택됨 · ${fmtSize(bytes)}`:""},
};

let settings = {theme:"caramel",lang:"en",include_subfolders:true,mode:"hash",keep_rule:"oldest"};
let folders = [];
let result = null;
let selected = new Set();
let keepPaths = new Set();
const $ = (id) => document.getElementById(id);
const t = () => I18N[settings.lang] || I18N.en;

function fmtSize(n){
  if(n<1024) return n+" B";
  const u=["KB","MB","GB","TB"]; let v=n;
  for(const s of u){ v/=1024; if(v<1024) return v.toFixed(1)+" "+s; }
  return v.toFixed(1)+" PB";
}
function fmtDate(sec){
  if(!sec) return "-";
  return new Date(sec*1000).toLocaleString(settings.lang==="ko"?"ko-KR":"en-US");
}
function esc(s){return String(s).replace(/[&<>"']/g,c=>({"&":"&amp;","<":"&lt;",">":"&gt;",'"':"&quot;","'":"&#39;"}[c]));}

function applyLang(){
  document.documentElement.lang = settings.lang;
  document.querySelectorAll("[data-i18n]").forEach(el=>{ const v=t()[el.dataset.i18n]; if(v) el.textContent=v; });
  document.querySelectorAll("[data-i18n-ph]").forEach(el=>{ const v=t()[el.dataset.i18nPh]; if(v) el.placeholder=v; });
  renderGroups(); updateSelInfo();
}
function applyTheme(){ document.documentElement.dataset.theme = settings.theme; $("themeSel").value = settings.theme; }
async function saveSettings(){ if(invoke) await invoke("save_settings",{settings}); }

function renderFolders(){
  $("folderList").innerHTML = folders.map((f,i)=>
    `<li><span>${esc(f)}</span><button data-remove="${i}" title="Remove">✕</button></li>`).join("");
  document.querySelectorAll("[data-remove]").forEach(b=>b.onclick=()=>{
    folders.splice(Number(b.dataset.remove),1); renderFolders();
  });
}
function addFolder(path){
  path = (path||"").trim();
  if(path && !folders.includes(path)){ folders.push(path); renderFolders(); }
}

function keepIndex(files, rule){
  let best=0;
  files.forEach((f,i)=>{
    if(i===0) return;
    const b=files[best];
    const better = rule==="newest" ? f.modified>b.modified
      : rule==="shortest_path" ? f.path.length<b.path.length
      : f.modified<b.modified;
    if(better) best=i;
  });
  return best;
}

function renderGroups(){
  const box=$("groupList");
  if(!result || !result.groups.length){ box.innerHTML=""; return; }
  box.innerHTML = result.groups.map(g=>{
    const rows=g.files.map(f=>{
      const keep=keepPaths.has(f.path), sel=selected.has(f.path);
      return `<tr class="${keep?"keep":""} ${sel?"selected":""}">
        <td><input type="checkbox" data-path="${esc(f.path)}" ${sel?"checked":""}></td>
        <td class="path">${esc(f.path)} ${keep?`<span class="badge">${t().keep}</span>`:""}</td>
        <td class="meta">${fmtSize(f.size)}</td>
        <td class="meta">${fmtDate(f.modified)}</td></tr>`;
    }).join("");
    return `<div class="group"><div class="group-head">
      <span>${t().group} ${g.id+1}</span><span>${g.files.length} ${t().copies}</span>
      <span>${fmtSize(g.size)}</span><span class="wasted">${t().wasted} ${fmtSize(g.wasted)}</span>
      </div><table>${rows}</table></div>`;
  }).join("");
  box.querySelectorAll("input[type=checkbox][data-path]").forEach(cb=>{
    cb.onchange=()=>{ cb.checked?selected.add(cb.dataset.path):selected.delete(cb.dataset.path);
      renderGroups(); updateSelInfo(); };
  });
}

function selectedBytes(){
  if(!result) return 0;
  let sum=0;
  for(const g of result.groups) for(const f of g.files) if(selected.has(f.path)) sum+=f.size;
  return sum;
}
function updateSelInfo(){ $("selInfo").textContent = t().selInfo(selected.size, selectedBytes()); }

let progStartedAt=0, progTimer=null, progLast="";
function progElapsed(){
  const s=Math.max(0,Math.round((Date.now()-progStartedAt)/1000));
  return (settings.lang==="ko"?"경과 ":"elapsed ")+
    (s<60?s+"s":Math.floor(s/60)+":"+String(s%60).padStart(2,"0"));
}
function showProgress(title,total){
  progStartedAt=Date.now(); progLast=total?`0 / ${total} (0%)`:"";
  $("progressPopup").classList.remove("hidden");
  $("progressTitle").textContent=title;
  const bar=$("progressBar");
  bar.classList.toggle("indeterminate",!total);
  bar.style.width=total?"0%":"";
  $("progressText").textContent=(total?`0 / ${total} (0%)\n`:"")+progElapsed();
  $("progressCancel").classList.remove("hidden");
  $("progressClose").classList.add("hidden");
  clearInterval(progTimer);
  progTimer=setInterval(()=>{
    if(!$("progressPopup").classList.contains("hidden") &&
       $("progressClose").classList.contains("hidden"))
      $("progressText").textContent=progLast+(progLast?"\n":"")+progElapsed();
  },500);
}
function setProgress(p){
  const titles={scan:t().scanning,hash:t().hashing,trash:t().trashing,move:t().moving};
  $("progressTitle").textContent=titles[p.phase]||t().scanning;
  const bar=$("progressBar");
  if(p.total){
    bar.classList.remove("indeterminate");
    const pct=Math.round(p.done*100/p.total);
    bar.style.width=pct+"%";
    progLast=`${p.done} / ${p.total} (${pct}%)\n${p.current||""}`;
  }else{
    bar.classList.add("indeterminate"); bar.style.width="";
    progLast=`${p.done}\n${p.current||""}`;
  }
  $("progressText").textContent=progLast+"\n"+progElapsed();
}
function finishProgress(text,state){
  clearInterval(progTimer);
  $("progressTitle").textContent=
    state==="error"?t().failed:state==="cancelled"?t().cancelled:t().done+" ✔";
  const bar=$("progressBar");
  bar.classList.remove("indeterminate");
  bar.style.width="100%";
  $("progressText").textContent=text+"\n"+progElapsed();
  $("progressCancel").classList.add("hidden");
  $("progressClose").classList.remove("hidden");
}

async function runScan(){
  if(!folders.length){ alert(t().noFolder); return; }
  settings.include_subfolders=$("includeSub").checked;
  settings.mode=document.querySelector("input[name=mode]:checked").value;
  settings.keep_rule=$("keepRule").value;
  await saveSettings();
  showProgress(t().scanning);
  try{
    result = DEMO ? demoResult() : await invoke("scan_cmd",{
      folders, includeSubfolders:settings.include_subfolders, mode:settings.mode});
    selected=new Set(); keepPaths=new Set();
    $("summary").innerHTML=t().summary(result);
    $("statusBar").textContent=t().statusDone(result)+(result.cancelled?` (${t().cancelled})`:"");
    finishProgress(t().statusDone(result)+(result.errors?.length?`\n${result.errors.slice(0,5).join("\n")}`:""),
      result.cancelled?"cancelled":(result.errors?.length?"error":undefined));
  }catch(e){ finishProgress(String(e),"error"); }
  renderGroups(); updateSelInfo();
}

function applyAutoSelect(){
  if(!result) return;
  const rule=$("keepRule").value;
  selected=new Set(); keepPaths=new Set();
  for(const g of result.groups){
    const keep=keepIndex(g.files,rule);
    g.files.forEach((f,i)=> i===keep ? keepPaths.add(f.path) : selected.add(f.path));
  }
  renderGroups(); updateSelInfo();
}

async function runOp(kind){
  const paths=[...selected];
  if(!paths.length){ alert(t().noSelection); return; }
  const dest=$("moveDest").value.trim();
  if(kind==="move" && !dest){ alert(t().noDest); return; }
  if(!confirm(kind==="trash"?t().confirmTrash:t().confirmMove)) return;
  showProgress(kind==="trash"?t().trashing:t().moving,paths.length);
  try{
    const r = DEMO ? {done:paths.length,failed:[],freed_bytes:selectedBytes(),cancelled:false}
      : kind==="trash" ? await invoke("trash_cmd",{paths})
      : await invoke("move_cmd",{paths,destDir:dest});
    const gone=new Set(paths.slice(0,r.done));
    if(result){
      for(const g of result.groups) g.files=g.files.filter(f=>!gone.has(f.path));
      result.groups=result.groups.filter(g=>g.files.length>1);
    }
    selected=new Set([...selected].filter(p=>!gone.has(p)));
    finishProgress(`${t().done}: ${r.done} / ${paths.length} · ${fmtSize(r.freed_bytes)}`+
      (r.cancelled?`\n${t().cancelled}`:"")+
      (r.failed.length?`\n${t().failed}:\n${r.failed.slice(0,5).join("\n")}`:""),
      r.cancelled?"cancelled":(r.failed.length?"error":undefined));
  }catch(e){ finishProgress(String(e),"error"); }
  renderGroups(); updateSelInfo();
}

function demoResult(){
  const now=Math.floor(Date.now()/1000);
  const mk=(path,size,age)=>({path,name:path.split("/").pop(),size,modified:now-age*86400});
  const groups=[
    {id:0,key:"a",size:4823449,wasted:9646898,files:[
      mk("/home/user/Pictures/2025/IMG_1042.jpg",4823449,210),
      mk("/home/user/Downloads/IMG_1042 (1).jpg",4823449,12),
      mk("/mnt/backup/photos/IMG_1042.jpg",4823449,210)]},
    {id:1,key:"b",size:1288490188,wasted:1288490188,files:[
      mk("/home/user/Videos/family-trip.mp4",1288490188,90),
      mk("/mnt/data/backup/family-trip.mp4",1288490188,90)]},
    {id:2,key:"c",size:7340032,wasted:7340032,files:[
      mk("/home/user/Documents/report-final.pdf",7340032,40),
      mk("/home/user/Desktop/report-final.pdf",7340032,3)]},
  ];
  return {groups,scanned_files:12480,scanned_bytes:48318382080,duplicate_files:4,
    wasted_bytes:2285892118,cancelled:false,errors:[]};
}

async function init(){
  $("themeSel").innerHTML=THEMES.map(x=>`<option value="${x}">${x}</option>`).join("");
  if(invoke){
    try{ settings={...settings,...await invoke("get_settings")}; }catch(e){}
    if(listen) await listen("progress",e=>setProgress(e.payload));
  }
  applyTheme();
  $("langSel").value=settings.lang;
  $("includeSub").checked=settings.include_subfolders;
  $("keepRule").value=settings.keep_rule;
  const radio=document.querySelector(`input[name=mode][value="${settings.mode}"]`);
  if(radio) radio.checked=true;
  applyLang();

  $("themeSel").onchange=e=>{settings.theme=e.target.value;applyTheme();saveSettings();};
  $("langSel").onchange=e=>{settings.lang=e.target.value;applyLang();saveSettings();};
  $("addFolderBtn").onclick=()=>{addFolder($("folderInput").value);$("folderInput").value="";};
  $("folderInput").onkeydown=e=>{if(e.key==="Enter")$("addFolderBtn").click();};
  $("scanBtn").onclick=runScan;
  $("autoBtn").onclick=applyAutoSelect;
  $("clearSelBtn").onclick=()=>{selected=new Set();renderGroups();updateSelInfo();};
  $("trashBtn").onclick=()=>runOp("trash");
  $("moveBtn").onclick=()=>runOp("move");
  $("progressCancel").onclick=async()=>{ if(invoke) await invoke("cancel_cmd"); };
  $("progressClose").onclick=()=>$("progressPopup").classList.add("hidden");
  document.addEventListener("dragover",e=>e.preventDefault());
  document.addEventListener("drop",e=>{
    e.preventDefault();
    for(const f of e.dataTransfer.files) if(f.path) addFolder(f.path);
  });
  if(DEMO){
    $("demoBadge").classList.remove("hidden");
    folders=["/home/user/Pictures","/home/user/Downloads","/mnt/backup"];
    renderFolders();
    result=demoResult();
    $("summary").innerHTML=t().summary(result);
    $("statusBar").textContent=t().statusDone(result);
    applyAutoSelect();
  }
}
init();
