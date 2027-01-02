//! Muse 互联（Muse Network）自动建链脚本。
//!
//! 核心 RPC 调用逻辑移植自 muse-launcher（seekstars306/muse-launcher，MIT）
//! 的 `MuseNetworkPoolHelper.java`：
//!   - 来源：`buildSharedJsPrelude` 中的 `genUuid / isTransportObj / findMuseTransport /
//!     waitMuseTransport / rpcCall`；
//!   - 主号：`peers.invites.create`（`offered_preset: "trusted"`）生成 `https://muse.ai/peer/accept#pc1.xxx` 邀请链接；
//!   - 子号：`peers.invites.accept`（`fragment: "pc1.xxx"`）接受邀请，再 `peers.status` 取自己的 muse_id。
//!
//! 与原实现不同：这里不用常驻 WebView 内的轮询脚本，而是由 Rust 在账号 WebView 里启动一次
//! 异步任务并把结果写到 `window.__museNetJob`，Rust 再定时读取（见 `muse_net_run_job`）。

/// 同步读取任务结果用。
pub const READ_JOB_JS: &str = "JSON.stringify(window.__museNetJob || null)";

/// 清理任务标记。
pub const CLEAR_JOB_JS: &str = "window.__museNetJob = null;";

/// 共享前置：在 Muse 页面的 React 树里寻找应用自己的传输通道 `sendRequest`。
const PRELUDE_JS: &str = r#"
function museNetGenUuid(){
  try{ if(window.crypto && typeof crypto.randomUUID === 'function') return crypto.randomUUID(); }catch(e){}
  return 'xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx'.replace(/[xy]/g, function(c){
    var r = Math.random() * 16 | 0, v = c === 'x' ? r : (r & 3 | 8);
    return v.toString(16);
  });
}
function museNetIsTransport(v){
  return !!(v && typeof v === 'object' && typeof v.sendRequest === 'function'
    && (typeof v.ensureLiveConnection === 'function' || typeof v.waitForTransport === 'function')
    && v.gatewayUrl);
}
function museNetFindTransport(){
  try{
    function getFiber(el){ if(!el) return null; var ks = Object.keys(el); for(var i = 0; i < ks.length; i++){ if(ks[i].indexOf('__reactFiber$') === 0 || ks[i].indexOf('__reactContainer$') === 0) return el[ks[i]]; } return null; }
    var best = null;
    function checkObj(v){ if(!museNetIsTransport(v)) return null; if(v.isReady) return v; if(!best) best = v; return null; }
    function inspectFiber(cur){
      if(!cur) return null;
      var p = cur.memoizedProps, r;
      if(p){ r = checkObj(p.value) || checkObj(p); if(r) return r; }
      if(cur.type && typeof cur.type === 'object'){ r = checkObj(cur.type._currentValue); if(r) return r; }
      var ms = cur.memoizedState, mhop = 0;
      while(ms && mhop < 30){ var v = ms.memoizedState; if(v){ r = checkObj(v) || (v.current ? checkObj(v.current) : null); if(r) return r; } ms = ms.next; mhop++; }
      return null;
    }
    var anchors = document.querySelectorAll('main,[role="main"],textarea,[contenteditable="true"],button,nav,a');
    var roots = [];
    for(var ai = 0; ai < anchors.length && ai < 12; ai++){
      var f = getFiber(anchors[ai]); var hop = 0;
      while(f && hop < 200){ var hit = inspectFiber(f); if(hit) return hit; if(!f.return && roots.indexOf(f) < 0) roots.push(f); f = f.return; hop++; }
    }
    var extra = [document, document.documentElement, document.body, document.getElementById('__next')];
    for(var ei = 0; ei < extra.length; ei++){
      var ef = getFiber(extra[ei]); if(ef && ef.current) ef = ef.current; if(ef && roots.indexOf(ef) < 0) roots.push(ef);
    }
    var q = roots.slice(), head = 0, seen = 0;
    while(head < q.length && seen < 18000){
      var cur = q[head++]; seen++; if(!cur) continue;
      var hit2 = inspectFiber(cur); if(hit2) return hit2;
      if(cur.child) q.push(cur.child);
      if(cur.sibling) q.push(cur.sibling);
    }
    if(best) return best;
  }catch(e){}
  return null;
}
function museNetWaitTransport(maxMs){
  return new Promise(function(resolve){
    var deadline = Date.now() + (maxMs || 15000);
    var kicked = false;
    function step(){
      var tr = museNetFindTransport();
      if(tr && tr.isReady){ resolve(tr); return; }
      if(tr && !kicked){
        kicked = true;
        var waitFn = (typeof tr.waitForTransport === 'function') ? function(){ return tr.waitForTransport(); }
          : (typeof tr.ensureLiveConnection === 'function' ? function(){ return tr.ensureLiveConnection(); } : null);
        if(waitFn){ try{ Promise.resolve(waitFn()).then(function(){}, function(){}); }catch(e){} }
      }
      if(Date.now() >= deadline){ resolve(tr || null); return; }
      setTimeout(step, 350);
    }
    step();
  });
}
function museNetRpcCall(tr, method, params){
  var opts = tr && tr.targetKey ? { expectedTargetKey: tr.targetKey } : undefined;
  var p = opts ? tr.sendRequest(method, params || {}, opts) : tr.sendRequest(method, params || {});
  var timeoutMs = (method === 'peers.invites.accept' || method === 'peers.invites.create') ? 18000 : 12000;
  return new Promise(function(resolve, reject){
    var done = false;
    var tid = setTimeout(function(){ if(!done){ done = true; reject(new Error('rpc_timeout:' + method)); } }, timeoutMs);
    Promise.resolve(p).then(function(v){ if(!done){ done = true; clearTimeout(tid); resolve(v); } },
      function(e){ if(!done){ done = true; clearTimeout(tid); reject(e); } });
  });
}
"#;

/// 主号：生成互联邀请链接。`window.__museNetJob` 最终为
/// `{done:true, ok:true, url, fragment, relGenId}` 或 `{done:true, ok:false, error}`。
pub fn hub_start_js() -> String {
  let step = r#"
window.__museNetJob = { done: false, stage: 'boot' };
(function(){
  (async function(){
    try{
      window.__museNetJob.stage = 'wait_transport';
      var tr = await museNetWaitTransport(45000);
      if(!tr) throw new Error('no_transport');
      window.__museNetJob.stage = 'create_invite';
      var inv = null;
      try{ inv = await museNetRpcCall(tr, 'peers.invites.create', { create_request_id: museNetGenUuid(), offered_preset: 'trusted', short_link: true }); }
      catch(e1){ inv = await museNetRpcCall(tr, 'peers.invites.create', { create_request_id: museNetGenUuid(), short_link: true }); }
      var frag = inv && inv.fragment ? String(inv.fragment).trim() : '';
      var url = (frag && frag.indexOf('pc1.') === 0) ? ('https://muse.ai/peer/accept#' + frag) : String((inv && inv.url) || '').trim();
      if(!(url && url.indexOf('https://muse.ai/peer/accept#pc1.') === 0)) throw new Error('bad_invite_shape');
      if(!frag) frag = url.split('#')[1] || '';
      var relId = inv && inv.relationship_generation_id ? String(inv.relationship_generation_id) : '';
      window.__museNetJob = { done: true, ok: true, url: url, fragment: frag, relGenId: relId };
    }catch(e){
      window.__museNetJob = { done: true, ok: false, error: String((e && (e.message || e.code)) || e || 'error') };
    }
  })();
})();
"#;
  format!("{}\n{}", PRELUDE_JS, step)
}

/// 子号：接受主号的邀请（`fragment` 形如 `pc1.xxxx`）。
/// `window.__museNetJob` 最终为 `{done:true, ok:true, hubMuseId, workerMuseId, relGenId}` 或 `{done:true, ok:false, error}`。
pub fn worker_accept_js(fragment: &str) -> String {
  let frag_json = serde_json::to_string(fragment).unwrap_or_else(|_| "\"\"".to_string());
  let step = r#"
window.__museNetJob = { done: false, stage: 'boot' };
(function(){
  var FRAGMENT = __FRAGMENT__;
  (async function(){
    try{
      window.__museNetJob.stage = 'wait_transport';
      var tr = await museNetWaitTransport(45000);
      if(!tr) throw new Error('no_transport');
      window.__museNetJob.stage = 'accept_invite';
      var res = await museNetRpcCall(tr, 'peers.invites.accept', { fragment: FRAGMENT });
      var hMid = res && res.muse_id ? String(res.muse_id) : '';
      var relId = res && res.relationship_generation_id ? String(res.relationship_generation_id) : '';
      var wMid = '';
      try{
        var st = await museNetRpcCall(tr, 'peers.status', {});
        if(st) wMid = String(st.muse_id || st.local_muse_id || (st.identity && st.identity.muse_id) || '').trim();
      }catch(es){}
      try{
        // 让页面刷新互联列表（与 muse-launcher 的 invalidateMuseQueries 等价，best-effort）
        if(window.__maamMuseNetInvalidateHook) window.__maamMuseNetInvalidateHook();
      }catch(ei){}
      window.__museNetJob = { done: true, ok: true, hubMuseId: hMid, workerMuseId: wMid, relGenId: relId };
    }catch(e){
      window.__museNetJob = { done: true, ok: false, error: String((e && (e.message || e.code)) || e || 'error') };
    }
  })();
})();
"#;
  format!(
    "{}\n{}",
    PRELUDE_JS,
    step.replace("__FRAGMENT__", &frag_json)
  )
}

/// 把错误码翻译成用户可读的中文提示。
pub fn friendly_error(code: &str) -> String {
  let c = code.trim();
  match c {
    "no_transport" => "未找到 Muse 页面的互联通道：请确认该账号网页已加载完成（muse.ai 主页/聊天页可见）后重试".to_string(),
    "bad_invite_shape" => "Muse 返回的邀请链接格式异常，请重试".to_string(),
    s if s.starts_with("rpc_timeout:") => format!("Muse 服务响应超时（{s}），请检查该账号网络/代理后重试"),
    "" => "未知错误".to_string(),
    other => format!("Muse 互联失败：{other}"),
  }
}
