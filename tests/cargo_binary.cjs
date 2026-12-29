'use strict';
const {execFileSync}=require('node:child_process');
const path=require('node:path');
const cwd=path.join(__dirname,'..');

function binary(name,flags=[]){
 const output=execFileSync('cargo',['build','--offline','--locked',...flags,
  '--bin',name,'--message-format=json-render-diagnostics'],{cwd,encoding:'utf8'});
 const artifact=output.trim().split(/\r?\n/).map(line=>JSON.parse(line))
  .find(entry=>entry.target?.name===name&&entry.executable);
 if(!artifact)throw Error('Cargo did not produce '+name);
 return artifact.executable;
}

module.exports={binary};
