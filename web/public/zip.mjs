// ZIP32 STORE archive. Compressed images are already compressed; don't recompress.
const table = Uint32Array.from({length:256}, (_, n) => {
  for (let bit=0; bit<8; bit++) n=(n>>>1)^((n&1)?0xedb88320:0);
  return n>>>0;
});
const encoder = new TextEncoder();
function header(size, signature) {
  const data = new Uint8Array(size);
  const view = new DataView(data.buffer);
  view.setUint32(0,signature,true);
  return {data,view};
}
async function crc32(blob) {
  let crc=0xffffffff;
  const reader=blob.stream().getReader();
  try {
    while(true){
      const {done,value}=await reader.read();
      if(done)break;
      for(const byte of value)crc=(crc>>>8)^table[(crc^byte)&255];
    }
  } finally { reader.releaseLock(); }
  return (crc^0xffffffff)>>>0;
}
export async function makeZip(entries) {
  if(!entries.length||entries.length>21)throw new Error("Invalid archive entry count");
  const parts=[], directory=[], names=new Set();
  let offset=0, centralSize=0;
  for(const {name,blob} of entries){
    if(!name||name==="."||name===".."||/[\\/\x00-\x1f\x7f]/.test(name)||names.has(name))throw new Error("Unsafe or duplicate archive filename");
    names.add(name);
    const filename=encoder.encode(name);
    if(filename.length>65535||blob.size>128*1024*1024||offset+blob.size>129*1024*1024)throw new Error("Archive exceeds size limit");
    const crc=await crc32(blob);
    const local=header(30,0x04034b50), central=header(46,0x02014b50);
    const a=local.view,b=central.view;
    a.setUint16(4,20,true);a.setUint16(6,0x800,true);a.setUint16(12,33,true);
    a.setUint32(14,crc,true);a.setUint32(18,blob.size,true);a.setUint32(22,blob.size,true);a.setUint16(26,filename.length,true);
    b.setUint16(4,20,true);b.setUint16(6,20,true);b.setUint16(8,0x800,true);b.setUint16(14,33,true);
    b.setUint32(16,crc,true);b.setUint32(20,blob.size,true);b.setUint32(24,blob.size,true);b.setUint16(28,filename.length,true);b.setUint32(42,offset,true);
    parts.push(local.data,filename,blob);directory.push(central.data,filename);
    offset+=30+filename.length+blob.size;centralSize+=46+filename.length;
  }
  const end=header(22,0x06054b50);
  end.view.setUint16(8,entries.length,true);end.view.setUint16(10,entries.length,true);
  end.view.setUint32(12,centralSize,true);end.view.setUint32(16,offset,true);
  return new Blob([...parts,...directory,end.data],{type:"application/zip"});
}
