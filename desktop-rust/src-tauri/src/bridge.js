(() => {
  if (location.origin !== window.__ORIGIN) return;
  const call = (cmd, args) => window.__TAURI_INTERNALS__.invoke(cmd, args).catch(() => {});
  window.desktop = {
    platform: window.__PLATFORM,
    setBadge: n => call('badge', { n: Math.max(0, Math.floor(Number(n)) || 0) }),
    show: () => {},
    retry: () => location.reload()
  };
  class Note {
    constructor(title, o = {}) { call('notify', { title: String(title), body: String(o.body || '') }); }
    close() {}
    static get permission() { return 'granted'; }
    static requestPermission() { return Promise.resolve('granted'); }
  }
  window.Notification = Note;
  if (window.ServiceWorkerRegistration) ServiceWorkerRegistration.prototype.showNotification = (t, o) => { new Note(t, o); return Promise.resolve(); };
  window.open = url => { if (url) call('open', { url: new URL(url, location.href).href }); return null; };
  addEventListener('click', e => {
    const a = e.target.closest && e.target.closest('a[href]');
    if (!a || e.defaultPrevented || a.hasAttribute('download')) return;
    const u = new URL(a.href, location.href);
    if (!/^https?:$/.test(u.protocol)) return;
    const blank = a.target === '_blank';
    const login = !blank && /(^|\.)discord(app)?\.com$/i.test(u.hostname);
    if (blank || (u.origin !== location.origin && !login)) { e.preventDefault(); call('open', { url: u.href }); }
  });
})();
