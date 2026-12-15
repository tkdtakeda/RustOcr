/* モック用：書類の絵と、読み取った行の枠を描く */
window.MOCK_LINES=[
 {t:"御 請 求 書",w:30,s:.99},{t:"株式会社 青空商事 御中",w:46,s:.97},{t:"2026年12月15日",w:28,s:.98},
 {t:"下記のとおりご請求申し上げます。",w:58,s:.95},{t:"品名  数量  単価  金額",w:62,s:.93},
 {t:"コピー用紙 A4  10  480  4,800",w:66,s:.91},{t:"トナー カートリッジ 2 8,200 16,400",w:72,s:.88},
 {t:"手書き：お振込は月末までに",w:52,s:.54},{t:"合計 ¥23,320（税込）",w:44,s:.96},{t:"担当 たなか",w:26,s:.61}
];
function drawDoc(el,opt){opt=opt||{};const L=window.MOCK_LINES;
 L.forEach((l,i)=>{const top=8+i*8.6;
  const t=document.createElement('div');t.className='t';t.style.top=(top+.4)+'%';t.textContent=l.t;
  if(i===7||i===9){t.style.fontStyle='italic';t.style.fontFamily='cursive';}
  el.appendChild(t);
  if(opt.boxes!==false){const b=document.createElement('div');b.className='l'+(l.s<.7?' lo':'')+(i===opt.sel?' sel':'');
   b.style.top=top+'%';b.style.width=l.w+'%';el.appendChild(b);}
 });}
function fillLines(ul,opt){opt=opt||{};window.MOCK_LINES.forEach((l,i)=>{const li=document.createElement('li');
 li.className=(l.s<.7?'lo':'')+(i===opt.sel?' sel':'');
 li.innerHTML='<span class="n">'+(i+1)+'</span><span class="tx">'+l.t+'</span>'+(l.s<.7?'<span class="badge warn"><i class="fa-solid fa-triangle-exclamation"></i>要確認 '+Math.round(l.s*100)+'%</span>':'');
 ul.appendChild(li);});}
