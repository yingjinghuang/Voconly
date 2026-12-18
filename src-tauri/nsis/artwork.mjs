// Rebuild the NSIS artwork using Node only. Windows expects uncompressed
// bottom-up 24-bit bitmaps. Render in device pixels with edge antialiasing.
import fs from 'node:fs';

function bitmap(name, width, height, paint) {
  const pitch = (width * 3 + 3) & ~3;
  const file = Buffer.alloc(54 + pitch * height);
  file.write('BM');
  for (const [offset, value] of [[2,file.length],[10,54],[14,40],[18,width],[22,height],[34,pitch*height]]) {
    file.writeUInt32LE(value, offset);
  }
  file.writeUInt16LE(1,26);
  file.writeUInt16LE(24,28);
  for (let y=0;y<height;y++) {
    for (let x=0;x<width;x++) {
      const px=paint(x+0.5,y+0.5);
      const base=54+(height-1-y)*pitch+x*3;
      for (let c=0;c<3;c++) file[base+2-c]=Math.round(px[c]);
    }
  }
  const path = new URL(name+'.bmp', import.meta.url);
  if (process.argv.includes('--check')) {
    if (!fs.readFileSync(path).equals(file)) throw Error('Stale NSIS bitmap '+name);
  } else fs.writeFileSync(path,file);
}

const mint=[100,243,199], green=[5,118,92], white=[255,255,255], navy=[15,23,42];
const mix=(a,b,t)=>a.map((v,i)=>v+(b[i]-v)*Math.max(0,Math.min(1,t)));
const wave=[1,1,2,4,9,5,12,17,8,4,7,12,19,14,6,9,4,1,2,1,1];
function signal(bg,ink,x,y,spacing,radius,scale) {
  const k=Math.round(x/spacing);
  const height=wave[10+k];
  if (!height) return bg;
  const dist=Math.hypot(x-k*spacing,Math.max(0,Math.abs(y)-height*scale));
  return mix(bg,ink,radius+0.5-dist);
}

bitmap('header',150,57,(x,y)=>signal(white,mix(navy,green,x/95),x-77,y-28.5,5,1.55,0.94));
bitmap('sidebar',164,314,(x,y)=>{
  const u=x-82,v=y-157;
  let bg=mix(navy,[4,66,63],Math.exp(-((u-42)**2+(v+32)**2)/13600));
  const d=Math.hypot(u,v);
  for (const radius of [59,83,107,131,155]) {
    bg=mix(bg,mint,0.14*Math.max(0,1-Math.abs(d-radius)));
  }
  if (Math.abs(v)>65 && Math.floor(x)%10===2 && Math.floor(y)%10===2) bg=mix(bg,mint,0.19);
  return signal(bg,mix(white,mint,(x-12)/106),u,v,6.6,2.1,2.12);
});

// The app ICO includes two oversized frames NSIS cannot read. Package the
// existing small frames byte for byte with their own directory offsets.
const ico=fs.readFileSync(new URL('../icons/icon.ico',import.meta.url));
const entries=[];
for (let i=0;i<ico.readUInt16LE(4);i++) {
  const offset=6+16*i;
  const entry=Buffer.from(ico.subarray(offset,offset+16));
  if (![16,32,48,64].includes(entry[0])) continue;
  const start=entry.readUInt32LE(12);
  entries.push({entry, bytes:ico.subarray(start,start+entry.readUInt32LE(8))});
}
const directory=Buffer.from(ico.subarray(0,6));
directory.writeUInt16LE(entries.length,4);
let cursor=6+16*entries.length;
for (const {entry,bytes} of entries) {
  entry.writeUInt32LE(cursor,12);
  cursor+=bytes.length;
}
const icon=Buffer.concat([directory,...entries.map(i=>i.entry),...entries.map(i=>i.bytes)]);
const target=new URL('setup.ico',import.meta.url);
if (process.argv.includes('--check')) {
  if (!fs.readFileSync(target).equals(icon)) throw Error('Stale NSIS icon');
} else fs.writeFileSync(target,icon);
