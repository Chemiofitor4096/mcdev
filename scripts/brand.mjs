// Original pixel monogram. Generate transparent, native app icons at integer scales.
import { deflateSync, crc32 } from 'node:zlib';
import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
const app=join(dirname(fileURLToPath(import.meta.url)),'../apps/desktop');
const pixel=[
  '......aaaa......',
  '....aabbbbaa....',
  '..aabbbcccbb aa..'.replace(' ',''),
  'aabbbcccbbbdddaa',
  'abbbccbbbdddddga',
  'aebbbbbdddddggga',
  'aeeebdddddgfffga',
  'aeeeeeddgffggfga',
  'aefeeeaagfgfgfga',
  'aeffefaagfgfgfga',
  'aefffaaagfggggga',
  'aaefeeaaggggggaa',
  '..aaeeaaggggaa..',
  '....aaaaggaa....',
  '......aaaa......',
  '................',
];
const colors={'.':[0,0,0,0],a:[17,54,61,255],b:[82,209,166,255],c:[189,244,172,255],d:[49,181,151,255],e:[22,134,119,255],f:[232,255,226,255],g:[16,87,86,255]};
function num(n){const a=Buffer.alloc(4);a.writeUInt32BE(n);return a}
function chunk(type,body){const block=Buffer.concat([Buffer.from(type),body]);return Buffer.concat([num(body.length),block,num(crc32(block))])}
function png(size){
  const rows=[];
  for(let y=0;y<size;y++){
    rows.push(0);
    for(let x=0;x<size;x++)rows.push(...colors[pixel[Math.floor(16*y/size)][Math.floor(16*x/size)]]);
  }
  return Buffer.concat([Buffer.from('89504e470d0a1a0a','hex'),chunk('IHDR',Buffer.concat([num(size),num(size),Buffer.from([8,6,0,0,0])])),chunk('IDAT',deflateSync(Buffer.from(rows))),chunk('IEND',Buffer.alloc(0))])
}
const images=[16,32,48,64,128,256].map(size=>({size,bytes:png(size)}));
const dir=join(app,'src-tauri/icons');
mkdirSync(dir,{recursive:true});mkdirSync(join(app,'public'),{recursive:true});
writeFileSync(join(app,'public/mark.png'),png(64));
writeFileSync(join(dir,'icon.png'),png(128));writeFileSync(join(dir,'tray.png'),png(32));
const dirents=[];let offset=6+images.length*16;
for(const {size,bytes} of images){
  const e=Buffer.alloc(16);e[0]=e[1]=size%256;e.writeUInt16LE(1,4);e.writeUInt16LE(32,6);
  e.writeUInt32LE(bytes.length,8);e.writeUInt32LE(offset,12);offset+=bytes.length;dirents.push(e);
}
writeFileSync(join(dir,'icon.ico'),Buffer.concat([Buffer.from([0,0,1,0,images.length,0]),...dirents,...images.map(f=>f.bytes)]));
