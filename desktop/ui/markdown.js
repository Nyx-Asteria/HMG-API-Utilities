"use strict";
(function(root){
 // Bounded, non-executable Markdown subset. Raw HTML is always literal text;
 // remote images are never loaded, and link destinations are displayed, not navigated.
 function inline(text){
  const tokens=[], re=/(`[^`\n]+`|\*\*[^*\n]+\*\*|__[^_\n]+__|\*[^*\n]+\*|\[[^\]\n]+\]\([^\s)]+\))/g;
  let pos=0;
  for(const match of text.matchAll(re)){
   if(match.index>pos)tokens.push({kind:"text",text:text.slice(pos,match.index)});
   const v=match[0];
   if(v.startsWith("`"))tokens.push({kind:"code",text:v.slice(1,-1)});
   else if(v.startsWith("**")||v.startsWith("__"))tokens.push({kind:"strong",text:v.slice(2,-2)});
   else if(v.startsWith("*"))tokens.push({kind:"em",text:v.slice(1,-1)});
   else{const m=v.match(/^\[([^\]]+)\]\(([^)]+)\)$/);tokens.push({kind:"text",text:m[1]+" ("+m[2]+")"});}
   pos=match.index+v.length;
  }
  if(pos<text.length)tokens.push({kind:"text",text:text.slice(pos)});
  return tokens;
 }
 function blocks(input){
  const text=String(input||"No changelog supplied.").slice(0,200000).replace(/\r\n?/g,"\n");
  const lines=text.split("\n"),out=[];
  let i=0;
  const cells=s=>s.trim().replace(/^\||\|$/g,"").split("|").map(x=>x.trim());
  while(i<lines.length){
   const line=lines[i++];
   if(!line.trim())continue;
   if(/^\s*```/.test(line)){const buf=[];while(i<lines.length&&!/^\s*```\s*$/.test(lines[i]))buf.push(lines[i++]);if(i<lines.length)i++;out.push({kind:"code",text:buf.join("\n")});continue;}
   const h=line.match(/^(#{1,6})\s+(.+)$/);
   if(h){out.push({kind:"heading",level:Math.min(5,h[1].length+2),text:h[2]});continue;}
   if(/^\s*([-*_])(?:\s*\1){2,}\s*$/.test(line)){out.push({kind:"rule"});continue;}
   if(line.includes("|")&&i<lines.length&&/^\s*\|?\s*:?-{3,}/.test(lines[i])&&cells(lines[i]).every(x=>/^:?-{3,}:?$/.test(x))){const rows=[cells(line)];i++;while(i<lines.length&&lines[i].includes("|")&&lines[i].trim())rows.push(cells(lines[i++]));out.push({kind:"table",rows});continue;}
   const list=line.match(/^\s*([-+*]|\d+[.)])\s+(.+)$/);
   if(list){const ordered=/^\d/.test(list[1]),items=[list[2]];while(i<lines.length){const m=lines[i].match(/^\s*([-+*]|\d+[.)])\s+(.+)$/);if(!m||/^\d/.test(m[1])!==ordered)break;items.push(m[2]);i++;}out.push({kind:"list",ordered,items});continue;}
   if(/^>\s?/.test(line)){out.push({kind:"quote",text:line.replace(/^>\s?/,"")});continue;}
   out.push({kind:"paragraph",text:line});
  }
  return out;
 }
 function render(doc,input){
  const root=doc.createElement("div");root.className="release-notes";
  function appendInline(node,text){for(const t of inline(text)){if(t.kind==="text")node.append(doc.createTextNode(t.text));else{const e=doc.createElement(t.kind);e.textContent=t.text;node.append(e);}}}
  function child(tag,text){const e=doc.createElement(tag);appendInline(e,text);return e;}
  for(const b of blocks(input)){
   if(b.kind==="heading")root.append(child("h"+b.level,b.text));
   else if(b.kind==="code"){const pre=doc.createElement("pre"),code=doc.createElement("code");code.textContent=b.text;pre.append(code);root.append(pre);}
   else if(b.kind==="rule")root.append(doc.createElement("hr"));
   else if(b.kind==="list"){const list=doc.createElement(b.ordered?"ol":"ul");for(const item of b.items)list.append(child("li",item));root.append(list);}
   else if(b.kind==="table"){const table=doc.createElement("table");for(const [i,row] of b.rows.entries()){const tr=doc.createElement("tr");for(const v of row)tr.append(child(i?"td":"th",v));table.append(tr);}root.append(table);}
   else root.append(child(b.kind==="quote"?"blockquote":"p",b.text));
  }
  return root;
 }
 const api={inline,blocks,render};
 if(typeof module!=="undefined"&&module.exports)module.exports=api;else root.SparkMarkdown=api;
})(typeof globalThis!=="undefined"?globalThis:this);
