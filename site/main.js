// Points the download buttons at the right file from the latest GitHub release,
// Everything still works if the request fails: the links fall back to the release page.
(() => {
  const REPO = "ayedat/balatro-mod-menu";
  const OS_NAMES = { windows: "Windows", mac: "macOS", linux: "Linux" };
  const PICK = {
    windows: [/_x64-setup\.exe$/i, /\.msi$/i],
    mac: [/universal\.dmg$/i, /\.dmg$/i],
    linux: [/\.AppImage$/i, /\.deb$/i],
  };

  function detectOS() {
    const p = (navigator.userAgentData?.platform || navigator.platform || navigator.userAgent).toLowerCase();
    if (p.includes("win")) return "windows";
    if (p.includes("mac") && !/iphone|ipad/.test(navigator.userAgent.toLowerCase())) return "mac";
    if (p.includes("linux") && !/android/.test(navigator.userAgent.toLowerCase())) return "linux";
    return null;
  }

  const os = detectOS();
  const label = document.getElementById("dl-label");
  if (os) {
    label.textContent = `Download for ${OS_NAMES[os]}`;
    document.querySelector(`.dl[data-os="${os}"]`)?.classList.add("current");
  }

  fetch(`https://api.github.com/repos/${REPO}/releases/latest`, { headers: { Accept: "application/vnd.github+json" } })
    .then((r) => (r.ok ? r.json() : Promise.reject(r.status)))
    .then((rel) => {
      const assets = rel.assets || [];
      const find = (key) => {
        for (const re of PICK[key]) {
          const a = assets.find((x) => re.test(x.name));
          if (a) return a.browser_download_url;
        }
        return null;
      };
      for (const key of Object.keys(PICK)) {
        const url = find(key);
        if (!url) continue;
        document.querySelector(`.dl[data-os="${key}"]`)?.setAttribute("href", url);
        if (key === os) document.getElementById("dl-main").setAttribute("href", url);
      }
      if (rel.tag_name) document.getElementById("dl-version").textContent = `Version ${rel.tag_name.replace(/^v/, "")}`;
    })
    .catch(() => {});

})();
