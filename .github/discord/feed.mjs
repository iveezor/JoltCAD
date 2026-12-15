import {createHash} from 'node:crypto';
export const home = 'https://github.com/iveezor/JoltCAD';
const endpoint = 'https://api.github.com/repositories/1494317954/releases';
export const digest = v => createHash('sha256').update(JSON.stringify(v)).digest('hex');
const check = (ok,msg) => { if (!ok) throw Error(msg); };

export async function fetchReleases(transport=fetch) {
  const releases=new Map();
  for(let page=1;page<=20;page++) {
    const res=await transport(endpoint+'?per_page=100&page='+page,{
      headers:{'User-Agent':'DCode-JoltCAD/1.0',Accept:'application/vnd.github+json'},
      redirect:'error',signal:AbortSignal.timeout(20000)
    });
    check(res.ok,'GitHub HTTP '+res.status);
    const rows=await res.json();
    check(Array.isArray(rows),'Unexpected GitHub response');
    for(const r of rows) {
      if(r.draft || !r.published_at) continue;
      check(Number.isSafeInteger(r.id) && r.id>0 && Number.isFinite(Date.parse(r.published_at)) &&
        typeof r.tag_name==='string' && Array.isArray(r.assets) &&
        r.html_url?.startsWith(home+'/releases/tag/'),'Invalid release identity');
      // Ignore promotional prereleases such as composer-cut, but include product betas.
      if(r.prerelease && !/\d+\.\d+/.test(r.tag_name) && !r.assets.some(a=>/^joltcad-.*(windows|linux|macos)/i.test(a.name))) continue;
      releases.set(r.id,r);
    }
    if(rows.length<100) return [...releases.values()].sort((a,b)=>Date.parse(a.published_at)-Date.parse(b.published_at)||a.id-b.id);
  }
  throw Error('Too many release pages. Review pagination before syncing.');
}

function clip(s,n) {
  if(s.length<=n) return s;
  const cut=s.slice(0,n-1).replace(/\s+\S*$/,'').replace(/[\ud800-\udbff]$/,'');
  return cut+'…';
}
function clean(str) {
  return String(str||'').replace(/!\[[^\]]*\]\([^)]*\)/g,'')
    .replace(/\[([^\]]*)\]\([^)]*\)/g,'$1').replace(/https?:\/\/\S+/gi,'')
    .replace(/[<>@\u0000-\u001f\u007f\u202a-\u202e\u2066-\u2069]/g,' ')
    .replace(/[*_~\x60|\\]/g,'').replace(/\s+/g,' ').trim();
}
export function highlights(body) {
  const out=[];
  let fenced=false;
  for (let line of (body||'').split(/\r?\n/)) {
    line=line.trim();
    if (/^(\x60{3}|~~~)/.test(line)) { fenced=!fenced; continue; }
    if (!line||fenced||line.startsWith('|')) continue;
    const value=clean(line.replace(/^(?:#+\s*|[-+*]\s+|\d+\.\s+)/,''));
    if (/^(?:On \d+\.\d+|Upgrading from|Installation\b|Downloads?\b|Desktop downloads|Full Changelog|Checksums?\b|SHA256|Setup and verification)/i.test(value)) break;
    if (!value || /^(?:JoltCAD\s+v?\d|v?\d+\.\d+\.\d+$|What's (new|changed)$|Release notes$)/i.test(value)) continue;
    out.push(value);
    if (out.join('').length>=1280 || out.length===10) break;
  }
  return clip(out.join('\n'),1250)||'See the GitHub release for the complete change list.';
}
function downloads(r) {
  const kinds=[
    ['Windows x64',/windows[-_](x86_64|amd64|x64)\.(zip|exe|msi)$/i],
    ['macOS Apple silicon',/macos[-_](arm64|aarch64)\.(zip|dmg)$/i],
    ['macOS Intel',/macos[-_](x86_64|x64)\.(zip|dmg)$/i],
    ['Linux x64',/linux[-_](x86_64|amd64|x64)\.(tar\.gz|zip|appimage)$/i]
  ];
  const links=[];
  for(const [label,rx] of kinds) {
    const asset=r.assets.find(a=>a.state==='uploaded' && rx.test(a.name) &&
      /^[\w.+-]+$/.test(a.name) && a.browser_download_url===home+'/releases/download/'+encodeURIComponent(r.tag_name)+'/'+a.name);
    if(asset && asset.browser_download_url.length<300 && /^[a-zA-Z0-9._+-]+$/.test(r.tag_name)) links.push('['+label+']('+asset.browser_download_url+')');
  }
  return links.length?'**Downloads**\n'+links.join('\n'):'See the GitHub release for available downloads.';
}
export function card(r,key) {
  const preview=r.prerelease?'Preview':'Release';
  const stamp='<t:'+Math.floor(Date.parse(r.published_at)/1000)+':D>';
  const tag=clip(clean(r.tag_name),90);
  const title=clip(clean(r.name),140);
  const heading=title && title.includes(tag.replace(/^v/,'')) ? (/^joltcad\b/i.test(title)?title:'JoltCAD '+title) : 'JoltCAD '+tag;
  const main=key==='releases'?downloads(r):highlights(r.body);
  const body='## '+(key==='releases'?heading:'What changed in JoltCAD '+tag)+'\n-# '+preview+'   ·   '+stamp+'\n\n'+main;
  const link=(label,url)=>'['+label+']('+url+')';
  const target=/^[a-zA-Z0-9._+-]+$/.test(r.tag_name) && r.html_url.length<=500?r.html_url:home+'/releases';
  const buttons=key==='releases'?[link('Release on GitHub',target),link('Setup and verification',home+'/blob/main/docs/BUILDING.md')]:
    [link('Full release',target),link('All release notes',home+'/blob/main/RELEASE.md')];
  return {components:[{type:17,accent_color:0xb4ff48,components:[
    {type:12,items:[{media:{url:'attachment://'+key+'.jpg'},description:'JoltCAD '+key}]},
    {type:10,content:body+'\n\n'+buttons.join('   ·   ')}
  ]}],allowed_mentions:{parse:[]}};
}
