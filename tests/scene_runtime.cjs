'use strict';

const fs=require('node:fs');
const path=require('node:path');
const web=path.join(__dirname,'../web');
const html=fs.readFileSync(path.join(web,'index.html'),'utf8');
// Run the packaged Scene scripts in order. Filename handling belongs to the workspace.
const scripts=html.matchAll(/<script defer src="\/web\/(runtime\/wasm\.js|scene\/[^"]+\.js)"><\/script>/g);
module.exports=Array.from(scripts,match=>match[1])
 .filter(name=>name!=='scene/filename.js')
 .map(name=>fs.readFileSync(path.join(web,name),'utf8'))
 .join('\n');
