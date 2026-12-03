import {makeZip} from "./zip.mjs";
const $ = id => document.getElementById(id);
const MAX_FILE = 32 * 1024 * 1024;
const MAX_TOTAL = 128 * 1024 * 1024;
const MAX_FILES = 20;
const EXT = {jpeg:"jpg", png:"png", webp:"webp"};
let archiveEntries = [], archiveReport = [], archiveToken = 0, preparing = false;
let files = [], urls = [], worker = null, generation = 0, running = false, pendingCancel = null;
const bytes = n => n >= 1024 * 1024 ? (n / (1024 * 1024)).toFixed(2) + " MiB" : n >= 1024 ? (n / 1024).toFixed(1) + " KiB" : n + " B";

function node(tag, text, className) {
  const element = document.createElement(tag);
  if (text !== undefined) element.textContent = text;
  if (className) element.className = className;
  return element;
}
function releaseResults() {
  archiveToken++; preparing=false; archiveEntries=[]; archiveReport=[];
  $("archive").hidden=true; $("archive-link").hidden=true;
  $("archive-link").removeAttribute("href"); $("archive-status").textContent="";
  for (const url of urls) URL.revokeObjectURL(url);
  urls = [];
  $("results").replaceChildren();
  $("progress").value = 0;
  $("progress-label").textContent = "Ready";
}
function update() {
  $("queue").replaceChildren();
  files.forEach(file => {
    const row = node("li");
    row.append(node("span",file.name),node("span",bytes(file.size)));
    $("queue").append(row);
  });
  $("selection").textContent = files.length ? files.length + " selected · " + bytes(files.reduce((sum,f)=>sum+f.size,0)) : "No images selected.";
  $("start").disabled = running || !files.length;
  $("clear").disabled = running || !files.length;
  $("cancel").disabled = !running;
  for (const id of ["files","size","unit","format","quality","resize","alpha"]) $(id).disabled = running;
  document.querySelectorAll(".preset").forEach(button=>button.disabled=running);
  $("archive").hidden = running || !archiveEntries.length;
  $("prepare-archive").disabled = preparing;
  const mode = $("format").value;
  $("quality-field").hidden = mode !== "jpeg" && mode !== "webp-lossy";
  $("quality-label").textContent = mode === "webp-lossy" ? "Minimum WebP quality" : "Minimum JPEG quality";
  $("alpha-field").hidden = $("format").value !== "jpeg";
}
function select(incoming) {
  if (running) return;
  const accepted = [], rejected = [];
  let total = 0;
  for (const f of incoming) {
    if (!/\.(jpe?g|png|webp)$/i.test(f.name) || f.size === 0 || f.size > MAX_FILE ||
        accepted.length >= MAX_FILES || total + f.size > MAX_TOTAL) {
      rejected.push(f.name);
      continue;
    }
    accepted.push(f); total += f.size;
  }
  files = accepted;
  releaseResults();
  update();
  $("status").textContent = rejected.length ? "Skipped " + rejected.length + " unsupported, oversized or excess files. " + accepted.length + " accepted." : accepted.length ? "Ready to compress." : "Choose images to begin.";
}
function render(file, reply, index, format) {
  const row = node("article",undefined,"result");
  row.dataset.state = reply.ok ? "ok" : "error";
  const visual = node("span","—","muted");
  const detail = node("div");
  const fileLabel = node("strong",file.name);
  fileLabel.id = `result-file-${index}`;
  detail.append(fileLabel);
  if (reply.ok) {
    const report = reply.report;
    const imageFormat = format === "png-palette" ? "png" : format === "webp-lossy" ? "webp" : format;
    const blob = new Blob([reply.bytes],{type:"image/"+imageFormat});
    const safeStem = file.name.replace(/\.[^.]+$/, "").replace(/[^\p{L}\p{N}._-]/gu,"_").slice(0,100) || "image";
    const filename = safeStem+"."+String(index+1)+".stealth."+EXT[imageFormat];
    archiveEntries.push({name:filename,blob});
    archiveReport.push({input:file.name,output:filename,status:"ok",input_bytes:file.size,...report});
    const url = URL.createObjectURL(blob);
    // Use a separate binary download URL. Firefox may treat a URL already
    // rendered as an image as an inline navigation rather than a download.
    const downloadUrl = URL.createObjectURL(blob.slice(0, blob.size, "application/octet-stream"));
    urls.push(url, downloadUrl);
    const image = node("img");
    image.src = url; image.alt = "Compressed preview of " + file.name; image.loading = "lazy";
    const delta = 100 * (1-report.output_bytes/file.size);
    detail.append(node("p",bytes(file.size)+" → "+bytes(report.output_bytes)+" · "+(delta>=0?delta.toFixed(1)+"% smaller":(-delta).toFixed(1)+"% larger")));
    detail.append(node("p",report.width+" × "+report.height+" · "+report.attempts+" attempts"+(report.resized?" · resized":""),"muted"));
    const download = node("a","Download");
    download.href = downloadUrl;
    download.download = filename;
    download.setAttribute("aria-describedby", fileLabel.id);
    if (imageFormat === "webp") {
      detail.append(node("p","If your browser opens WebP instead of saving it, use Prepare ZIP to download the original compressed bytes.","muted"));
    }
    row.append(image,detail,download);
  } else {
    archiveReport.push({input:file.name,status:"error",input_bytes:file.size,error:reply.error});
    detail.append(node("p",reply.error,"error"));
    row.append(visual,detail);
  }
  $("results").append(row);
}
async function prepareArchive(){
  if(running||preparing||!archiveEntries.length)return;
  const token=++archiveToken;
  preparing=true;update();
  $("archive-status").textContent="Preparing local archive…";
  try{
    const report=new Blob([JSON.stringify({schema_version:1,files:archiveReport},null,2)+"\n"],{type:"application/json"});
    const blob=await makeZip([...archiveEntries,{name:"stealth-report.json",blob:report}]);
    if(token!==archiveToken)return;
    const url=URL.createObjectURL(blob);
    const old=$("archive-link").getAttribute("href");
    if(old){URL.revokeObjectURL(old);urls=urls.filter(item=>item!==old);}
    urls.push(url);
    $("archive-link").href=url;$("archive-link").hidden=false;
    $("archive-status").textContent=archiveEntries.length+" image(s) + report · "+bytes(blob.size);
  }catch(error){if(token===archiveToken)$("archive-status").textContent=String(error);}
  finally{if(token===archiveToken){preparing=false;update();}}
}
$("prepare-archive").addEventListener("click",prepareArchive);
function stop(message) {
  const restoreFocus = document.activeElement === $("cancel");
  generation++;
  pendingCancel?.();
  worker?.terminate(); worker=null;
  running=false;
  $("status").textContent=message;
  update();
  if (restoreFocus) $("start").focus();
}
async function start() {
  if (running || !files.length) return;
  const size = Number($("size").value);
  const target = size*Number($("unit").value);
  if (!Number.isInteger(size)||size<1||size>16000||target<1000||target>16*1024*1024||target*files.length>MAX_TOTAL) {
    $("status").textContent="Enter a valid size; the combined output budget must not exceed 128 MiB.";
    return;
  }
  const options={target,format:$("format").value,quality:Number($("quality").value),resize:$("resize").checked,alpha:$("alpha").checked};
  const snapshot=[...files]; const token=++generation;
  const moveFocus = document.activeElement === $("start");
  running=true; releaseResults(); update();
  if (moveFocus) $("cancel").focus();
  $("progress").max=snapshot.length;
  let successes=0;
  try {
    worker=new Worker(new URL("./worker.js",import.meta.url),{type:"module"});
    for(let i=0;i<snapshot.length;i++){
      if(token!==generation)return;
      $("progress-label").textContent=(i+1)+" / "+snapshot.length;
      $("status").textContent="Compressing "+snapshot[i].name;
      const input=await snapshot[i].arrayBuffer();
      if(token!==generation)return;
      const reply=await new Promise((resolve,reject)=>{
        const current=worker;
        let timer;
        const finish=(fn,value)=>{clearTimeout(timer);pendingCancel=null;current.onmessage=null;current.onerror=null;current.onmessageerror=null;fn(value);};
        pendingCancel=()=>finish(reject,new Error("Cancelled"));
        current.onmessage=event=>{if(event.data.id===i)finish(resolve,event.data);};
        current.onerror=()=>finish(reject,new Error("Compression worker failed. Reload or try a smaller image."));
        current.onmessageerror=()=>finish(reject,new Error("Invalid worker response"));
        timer=setTimeout(()=>finish(reject,new Error("Compression timed out after 60 seconds. Try a smaller image.")),60000);
        current.postMessage({id:i,bytes:input,options},[input]);
      });
      if(token!==generation)return;
      render(snapshot[i],reply,i,options.format);
      successes+=Number(reply.ok);
      $("progress").value=i+1;
    }
    if(token===generation){$("progress-label").textContent="Finished";stop(successes+" of "+snapshot.length+" compressed successfully.");}
  }catch(error){
    if(token===generation){$("progress-label").textContent="Stopped";stop(String(error));}
  }
}
$("files").addEventListener("change",e=>{select([...e.target.files]);e.target.value="";});
for(const event of ["dragenter","dragover"]){$("dropzone").addEventListener(event,e=>{e.preventDefault();if(!running)$("dropzone").classList.add("drag");});}
$("dropzone").addEventListener("dragleave",()=>{$("dropzone").classList.remove("drag");});
$("dropzone").addEventListener("drop",e=>{e.preventDefault();$("dropzone").classList.remove("drag");select([...e.dataTransfer.files]);});
$("format").addEventListener("change",update);
$("quality").addEventListener("input",()=>$("quality-value").textContent=$("quality").value);
document.querySelectorAll(".preset").forEach(button=>button.addEventListener("click",()=>{$("size").value=button.dataset.size;$("unit").value="1000";}));
$("clear").addEventListener("click",()=>{select([]);$("files").focus();});
$("start").addEventListener("click",start);
$("cancel").addEventListener("click",()=>{$("progress-label").textContent="Cancelled";stop("Cancelled. Completed results are still available.");});
window.addEventListener("pagehide",event=>{if(running)stop("Cancelled when leaving the page.");if(!event.persisted)urls.forEach(url=>URL.revokeObjectURL(url));});
update();
