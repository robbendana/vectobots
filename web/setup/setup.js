/* VectoBots setup page. Plain script, no framework, no outside requests (except, once a server exists,
   its own address and the address service). Works from file://. All words are in `strings` (en, es).

   The cloud-init generator (`buildCloudInit`) is a pure function: the same file runs in Node for the tests
   (tests/plug-and-play/cloud-init.test.js). It has NO field for an AI key, and it takes only the HASH of the
   claim code, never the code. */
(function () {
  "use strict";

  // ---- Release settings. The release process replaces these three values (or the host sets
  //      window.VECTO_SETUP_CONFIG before this file loads). While they hold a <placeholder>, the page
  //      shows a "not connected" notice and refuses to make a setup text. -------------------------------
  var CONFIG = {
    releaseUrl: "<release-url>",          // folder with SHA256SUMS, SHA256SUMS.sig, install.sh and the files
    checkpointUrl: "<checkpoint-url>",    // the address service
    installSha256: "<install-sha256>",    // sha256 of deploy/install.sh in that release (pinned in the text)
    docsUrl: "<docs-url>",                // the advanced (terminal) steps
    reportUrl: "<report-url>",            // "report a problem" for the provider guides
    guideDate: "<guide-date>",            // the day each provider guide was last checked by a person
    minVersion: ""                        // oldest release the text accepts (rollback guard), like "1.0.0"; empty = none
  };
  if (typeof window !== "undefined" && window.VECTO_SETUP_CONFIG) {
    for (var ck in window.VECTO_SETUP_CONFIG) CONFIG[ck] = window.VECTO_SETUP_CONFIG[ck];
  }

  // ---- The setup text. Must equal deploy/cloud-init.template.yaml (a test checks it). -------------------
  var TEMPLATE = String.raw`#cloud-config
# VectoBots setup text. The setup page fills in the values in your browser.
# It is safe to read: it holds NO AI key and NO password. The claim code appears only as a
# fingerprint (hash), never as the code. Paste it once into the server company's
# "cloud-init" / "user data" box when you create the server.
write_files:
  - path: /etc/vectobots/install.env
    owner: root:root
    permissions: '0600'
    content: |
      RELEASE_URL='{{RELEASE_URL}}'
      CHECKPOINT_URL='{{CHECKPOINT_URL}}'
      INSTALL_ID='{{INSTALL_ID}}'
      MIN_VERSION='{{MIN_VERSION}}'  # MIN-VERSION-LINE (optional): the oldest release this text accepts, so an old signed release cannot be installed by mistake.
      CLAIM_HASH='sha256:{{CLAIM_HASH}}'
runcmd:
  - |
    set -eu
    curl -fsSL --retry 5 -o /root/vectobots-install.sh '{{RELEASE_URL}}/install.sh'
    echo '{{INSTALL_SHA256}}  /root/vectobots-install.sh' | sha256sum -c - || { echo 'VectoBots: the installer does not match its fingerprint, so it was NOT run.'; exit 1; }
    bash /root/vectobots-install.sh
`;

  // ---- Pure helpers (also used from Node) ---------------------------------------------------------------
  var URL_RE = /^(https:\/\/[A-Za-z0-9._~:\/-]+|http:\/\/(127\.0\.0\.1|localhost)(:[0-9]+)?(\/[A-Za-z0-9._~\/-]*)?)$/;
  var HEX64 = /^[0-9a-f]{64}$/;
  var ID_RE = /^[0-9a-f-]{32,40}$/;
  var VER_RE = /^[0-9]+(\.[0-9]+){0,3}$/;
  var HOST_RE = /^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?(\.[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?){1,3}$/;
  var ALPHABET = "23456789ABCDEFGHJKMNPQRSTUVWXYZ"; // 31 characters: no 0 O 1 I L
  // A claim code is 16 characters in four groups of four (about 80 bits). No look-alikes, so it can be read aloud or copied by hand.
  var GROUPS = 4, GROUP_LEN = 4;

  function fail(code, message) { var e = new Error(message); e.code = code; throw e; }

  // opts: releaseUrl, checkpointUrl, installSha256, installId, claimHash (hex).
  // There is deliberately no AI-key option. The claim code itself is never an input.
  function buildCloudInit(opts) {
    var o = opts || {};
    var releaseUrl = String(o.releaseUrl || "").replace(/\/+$/, "");
    var checkpointUrl = String(o.checkpointUrl || "").replace(/\/+$/, "");
    if (!URL_RE.test(releaseUrl)) fail("release_url", "release URL is not a valid address");
    if (!URL_RE.test(checkpointUrl)) fail("checkpoint_url", "checkpoint URL is not a valid address");
    if (!HEX64.test(String(o.installSha256 || ""))) fail("install_sha256", "installer fingerprint is not valid");
    var claimHash = String(o.claimHash || "").replace(/^sha256:/, "");
    if (!HEX64.test(claimHash)) fail("claim_hash", "claim code hash is not valid");
    if (!ID_RE.test(String(o.installId || ""))) fail("install_id", "install id is not valid");
    var minVersion = o.minVersion ? String(o.minVersion) : "";
    if (minVersion && !VER_RE.test(minVersion)) fail("min_version", "minimum version is not valid");
    var values = {
      RELEASE_URL: releaseUrl, CHECKPOINT_URL: checkpointUrl, INSTALL_SHA256: o.installSha256,
      INSTALL_ID: o.installId, CLAIM_HASH: claimHash, MIN_VERSION: minVersion
    };
    var lines = TEMPLATE.split("\n");
    if (!minVersion) lines = lines.filter(function (l) { return l.indexOf("MIN-VERSION-LINE") === -1; });
    return lines.join("\n").replace(/\{\{([A-Z_0-9]+)\}\}/g, function (m, name) {
      if (!Object.prototype.hasOwnProperty.call(values, name)) return m;
      return values[name];
    });
  }

  // Random characters without bias: bytes at or above 248 (= 31 * 8) are thrown away.
  function randomCode(getRandomValues) {
    var out = [], need = GROUPS * GROUP_LEN, buf = new Uint8Array(64);
    while (out.length < need) {
      getRandomValues(buf);
      for (var i = 0; i < buf.length && out.length < need; i++) {
        if (buf[i] < 248) out.push(ALPHABET.charAt(buf[i] % 31));
      }
    }
    var groups = [];
    for (var g = 0; g < GROUPS; g++) groups.push(out.slice(g * GROUP_LEN, (g + 1) * GROUP_LEN).join(""));
    return groups.join("-");
  }
  function normalizeCode(code) { return String(code).toUpperCase().replace(/[^A-Z0-9]/g, ""); }

  // sha256 of a string as hex. WebCrypto when there is one, else a small pure version (an http preview).
  function sha256Hex(text) {
    var bytes = new TextEncoder().encode(text);
    var c = (typeof globalThis !== "undefined" && globalThis.crypto) || null;
    if (c && c.subtle && c.subtle.digest) {
      return c.subtle.digest("SHA-256", bytes).then(function (buf) { return toHex(new Uint8Array(buf)); });
    }
    return Promise.resolve(toHex(sha256Bytes(bytes)));
  }
  function toHex(u8) { var s = ""; for (var i = 0; i < u8.length; i++) s += (u8[i] + 256).toString(16).slice(1); return s; }
  function sha256Bytes(msg) {
    var K = [], p = 2, n = 0;
    function isPrime(x) { for (var d = 2; d * d <= x; d++) if (x % d === 0) return false; return true; }
    var H = [];
    while (n < 64) { if (isPrime(p)) { if (n < 8) H[n] = (Math.pow(p, 1 / 2) % 1) * 4294967296 | 0; K[n] = (Math.pow(p, 1 / 3) % 1) * 4294967296 | 0; n++; } p++; }
    var l = msg.length, total = ((l + 9 + 63) >> 6) << 6, buf = new Uint8Array(total);
    buf.set(msg); buf[l] = 0x80;
    var dv = new DataView(buf.buffer);
    dv.setUint32(total - 8, Math.floor(l / 536870912)); dv.setUint32(total - 4, (l << 3) >>> 0);
    var w = new Array(64);
    function rr(x, k) { return (x >>> k) | (x << (32 - k)); }
    for (var off = 0; off < total; off += 64) {
      for (var i = 0; i < 16; i++) w[i] = dv.getUint32(off + i * 4);
      for (i = 16; i < 64; i++) {
        var s0 = rr(w[i - 15], 7) ^ rr(w[i - 15], 18) ^ (w[i - 15] >>> 3), s1 = rr(w[i - 2], 17) ^ rr(w[i - 2], 19) ^ (w[i - 2] >>> 10);
        w[i] = (w[i - 16] + s0 + w[i - 7] + s1) | 0;
      }
      var a = H[0], b = H[1], c = H[2], d = H[3], e = H[4], f = H[5], g = H[6], h = H[7];
      for (i = 0; i < 64; i++) {
        var S1 = rr(e, 6) ^ rr(e, 11) ^ rr(e, 25), ch = (e & f) ^ (~e & g), t1 = (h + S1 + ch + K[i] + w[i]) | 0;
        var S0 = rr(a, 2) ^ rr(a, 13) ^ rr(a, 22), mj = (a & b) ^ (a & c) ^ (b & c), t2 = (S0 + mj) | 0;
        h = g; g = f; f = e; e = (d + t1) | 0; d = c; c = b; b = a; a = (t1 + t2) | 0;
      }
      H = [(H[0] + a) | 0, (H[1] + b) | 0, (H[2] + c) | 0, (H[3] + d) | 0, (H[4] + e) | 0, (H[5] + f) | 0, (H[6] + g) | 0, (H[7] + h) | 0];
    }
    var out = new Uint8Array(32), odv = new DataView(out.buffer);
    for (i = 0; i < 8; i++) odv.setUint32(i * 4, H[i] >>> 0);
    return out;
  }

  function newInstallId(getRandomValues) {
    var b = new Uint8Array(16); getRandomValues(b); return toHex(b);
  }

  // The link can be  <page>#lang=es . The browser never sends what follows # to a server.
  function parseHash(hash) {
    var out = {}, s = String(hash || "").replace(/^#/, "");
    s.split("&").forEach(function (pair) {
      var i = pair.indexOf("=");
      if (i < 1) return;
      try { out[decodeURIComponent(pair.slice(0, i))] = decodeURIComponent(pair.slice(i + 1)); } catch (e) { /* ignore bad piece */ }
    });
    return out;
  }

  var STAGES = ["starting", "hardening", "downloading", "verifying", "installing", "naming", "starting_app", "certificate", "ready"];
  var FAILS = ["failed", "failed_verify", "failed_name", "failed_certificate"];
  // The status file is untrusted text from the network: only these exact words are ever used.
  function readStage(json) {
    var w = json && typeof json.stage === "string" ? json.stage : "";
    return STAGES.indexOf(w) !== -1 || FAILS.indexOf(w) !== -1 ? w : "";
  }

  function handoverMessage(t, address, code) {
    return t("handoverMsg", { address: address || "…", code: code });
  }

  // ---- Words. Every sentence the page shows is here, in English and Spanish. ---------------------------------
  var strings = {
    en: {
      langName: "English",
      title: "Set up your VectoBots",
      lead: "Your own server, set up for you. About 15 minutes once your server account is approved; most of it is waiting. That is an estimate, not a promise.",
      stepOf: "Step {n} of {total}",
      back: "Back", next: "Continue", startOver: "Start over", copy: "Copy", copied: "Copied",
      notConfigured: "Preview: this page is not connected to a release yet, so it cannot make a working setup text.",
      forOther: "I am setting this up for someone else",
      forOtherHelp: "At the end you get a hand-over screen. You never see their password, card or AI keys.",
      sizeTitle: "How big?",
      sizeHelp: "Pick the server size to rent. You can move to a bigger one later.",
      sizes: {
        lite: { name: "Lite", spec: "1 to 2 cores, 4 GB", fit: "Chat, jobs, Library, Boards and the phone app. Bot computers: avoid." },
        recommended: { name: "Recommended", spec: "2 to 4 cores, 8 GB, 100 GB", fit: "Everything in Lite, plus up to 3 Bot computers, read aloud and office previews." },
        studio: { name: "Studio", spec: "8 cores, 16 GB or more, 300 GB or more", fit: "Many Bot computers and short video clips." }
      },
      sizeNote: "The server company shows the price before you pay. The installer measures your server and sets itself to fit.",
      companyTitle: "Which company?",
      companyHelp: "Any company with a \"cloud-init\" or \"user data\" box works. Hetzner is our first choice.",
      companies: {
        hetzner: { name: "Hetzner", note: "Our first choice." },
        digitalocean: { name: "DigitalOcean", note: "Works the same way." },
        vultr: { name: "Vultr", note: "Works the same way." }
      },
      companyNote: "A new account can ask for an extra identity check. That can take hours. If it does, wait for their email or try another company.",
      claimTitle: "Your claim code",
      claimHelp: "Your new server stays locked until you enter this code, so nobody else can take it first. Save it somewhere safe.",
      claimSaved: "I saved the code",
      claimNote: "The setup text holds only a fingerprint of this code, never the code.",
      createTitle: "Create your server",
      createHelp: "Do these steps at {company}, then paste the text once.",
      guideChecked: "Guide last checked: {date}. Their screens change. If a step does not match what you see, report a problem.",
      reportProblem: "Report a problem",
      guides: {
        hetzner: [
          "Sign in to the Hetzner Cloud Console and open a project (or make a new one).",
          "Choose to add a server, and pick a location near you.",
          "Choose Ubuntu 24.04 as the image, and a server type that matches your size: {size}.",
          "Find the box called cloud-init (it may sit under an advanced section, or be called user data). Paste the setup text there.",
          "Do not add an SSH key; you do not need one. Create the server, then press the button below."
        ],
        digitalocean: [
          "Sign in to DigitalOcean and choose to create a Droplet.",
          "Pick a region near you and Ubuntu 24.04 as the image.",
          "Pick a size that matches yours: {size}.",
          "Look for an option to add user data or a cloud-init script (it may be under advanced options). Paste the setup text there.",
          "Choose a password or key option if it insists (you will not need it), create the Droplet, then press the button below."
        ],
        vultr: [
          "Sign in to Vultr and choose to deploy a new server.",
          "Pick a location near you and Ubuntu 24.04 as the operating system.",
          "Pick a plan that matches yours: {size}.",
          "Look for the cloud-init or user data box (it may be under additional features). Paste the setup text there.",
          "Deploy the server, then press the button below."
        ]
      },
      copyText: "Copy setup text", showText: "Show the text",
      textHelp: "This is the whole text. It has no AI key and no password.",
      iCreated: "I created the server",
      waitTitle: "Installing",
      waitWaiting: "Waiting for your server to answer. This can take a few minutes after you create it.",
      progress: "{n} of {total}: {label}",
      addressLabel: "Your address", addressFound: "Found your address.",
      addressManual: "Page does not find it? Type the address shown on the screen where you installed it:",
      addressGo: "Use this address",
      addressBad: "That does not look like an address.",
      readyTitle: "Your VectoBots is ready",
      readyHelp: "Open your address and enter your claim code. Then choose a password, add your AI key and say hi.",
      openIt: "Open my VectoBots", handoverLink: "Hand over to the owner",
      stages: {
        starting: "Starting up", hardening: "Locking the server down", downloading: "Downloading VectoBots",
        verifying: "Checking the download", installing: "Installing", naming: "Getting your address",
        starting_app: "Starting the app", certificate: "Getting the secure padlock", ready: "Ready"
      },
      stuckTitle: "Something went wrong?",
      tryAgain: "Try again", advanced: "Use the advanced steps",
      fails: {
        declined: { t: "The server company declined your card.", d: "Use another card or another company. Nothing was installed." },
        identity: { t: "The server company wants an extra identity check.", d: "This can take hours. Wait for their email, or try another company." },
        cutoff: { t: "The setup text was cut off when pasting.", d: "Copy the whole text again and paste it into an empty box." },
        small: { t: "The server is too small.", d: "Create a bigger one (Recommended or Studio) and paste the same text." },
        failed_verify: { t: "The download could not be checked.", d: "Nothing was installed. Try again later, and report a problem if it keeps happening." },
        failed_name: { t: "The address service did not answer.", d: "Nothing was guessed. Wait a few minutes and create the server again." },
        failed_certificate: { t: "The secure address did not come up in time.", d: "The server is installed. Wait a few minutes, then open the address again." },
        failed: { t: "The installer stopped.", d: "Try again with a new server, or use the advanced steps." }
      },
      stageWord: "What the server said: {word}",
      handoverTitle: "Hand over to the owner",
      handoverHelp: "You never saw a key, a card or an AI key, and you do not need to. Send the owner this message.",
      handoverAddress: "Address", handoverCode: "Claim code", handoverNone: "not found yet",
      handoverMsg: "Your VectoBots is ready at {address}. Open it and enter this claim code: {code}. Then choose your own password and add your AI key. I never saw either.",
      handoverCopy: "Copy message", handoverCodeType: "Type the claim code you saved",
      footPrivacy: "This page runs in your browser. It makes no analytics calls and stores nothing but this tab's progress. Once a server exists it checks only that server and the address service."
    },
    es: {
      langName: "Español",
      title: "Configura tu VectoBots",
      lead: "Tu propio servidor, configurado por ti sin terminal. Unos 15 minutos una vez aprobada tu cuenta del servidor; casi todo es espera. Es una estimación, no una promesa.",
      stepOf: "Paso {n} de {total}",
      back: "Atrás", next: "Continuar", startOver: "Empezar de nuevo", copy: "Copiar", copied: "Copiado",
      notConfigured: "Vista previa: esta página aún no está conectada a una versión, así que no puede crear un texto de instalación que funcione.",
      forOther: "Lo estoy configurando para otra persona",
      forOtherHelp: "Al final verás una pantalla de entrega. Nunca ves su contraseña, su tarjeta ni sus claves de IA.",
      sizeTitle: "¿De qué tamaño?",
      sizeHelp: "Elige el tamaño del servidor que vas a rentar. Después puedes pasar a uno más grande.",
      sizes: {
        lite: { name: "Lite", spec: "1 a 2 núcleos, 4 GB", fit: "Chat, tareas, Biblioteca, Tableros y la app del teléfono. Computadoras de Bots: mejor evitarlas." },
        recommended: { name: "Recomendado", spec: "2 a 4 núcleos, 8 GB, 100 GB", fit: "Todo lo de Lite, más hasta 3 computadoras de Bots, lectura en voz alta y vistas de documentos de oficina." },
        studio: { name: "Studio", spec: "8 núcleos, 16 GB o más, 300 GB o más", fit: "Muchas computadoras de Bots y videos cortos." }
      },
      sizeNote: "La empresa del servidor muestra el precio antes de pagar. El instalador mide tu servidor y se ajusta solo.",
      companyTitle: "¿Qué empresa?",
      companyHelp: "Sirve cualquier empresa con una caja de \"cloud-init\" o \"user data\". Hetzner es nuestra primera opción.",
      companies: {
        hetzner: { name: "Hetzner", note: "Nuestra primera opción." },
        digitalocean: { name: "DigitalOcean", note: "Funciona igual." },
        vultr: { name: "Vultr", note: "Funciona igual." }
      },
      companyNote: "Una cuenta nueva puede pedir una verificación de identidad extra. Puede tardar horas. Si pasa, espera su correo o prueba otra empresa.",
      claimTitle: "Tu código de reclamo",
      claimHelp: "Tu servidor nuevo queda bloqueado hasta que escribas este código, para que nadie más lo tome primero. Guárdalo en un lugar seguro.",
      claimSaved: "Ya guardé el código",
      claimNote: "El texto de instalación solo lleva una huella de este código, nunca el código.",
      createTitle: "Crea tu servidor",
      createHelp: "Haz estos pasos en {company} y pega el texto una sola vez.",
      guideChecked: "Guía revisada por última vez: {date}. Sus pantallas cambian. Si un paso no coincide con lo que ves, reporta un problema.",
      reportProblem: "Reportar un problema",
      guides: {
        hetzner: [
          "Entra a la consola de Hetzner Cloud y abre un proyecto (o crea uno nuevo).",
          "Elige agregar un servidor y escoge una ubicación cercana.",
          "Elige Ubuntu 24.04 como imagen y un tipo de servidor que coincida con tu tamaño: {size}.",
          "Busca la caja llamada cloud-init (puede estar en una sección avanzada o llamarse user data). Pega ahí el texto de instalación.",
          "No agregues una llave SSH; no la necesitas. Crea el servidor y luego presiona el botón de abajo."
        ],
        digitalocean: [
          "Entra a DigitalOcean y elige crear un Droplet.",
          "Escoge una región cercana y Ubuntu 24.04 como imagen.",
          "Escoge un tamaño que coincida con el tuyo: {size}.",
          "Busca la opción para agregar user data o un script cloud-init (puede estar en opciones avanzadas). Pega ahí el texto de instalación.",
          "Si insiste en una contraseña o llave, elige una (no la vas a necesitar), crea el Droplet y luego presiona el botón de abajo."
        ],
        vultr: [
          "Entra a Vultr y elige desplegar un servidor nuevo.",
          "Escoge una ubicación cercana y Ubuntu 24.04 como sistema operativo.",
          "Escoge un plan que coincida con el tuyo: {size}.",
          "Busca la caja de cloud-init o user data (puede estar en funciones adicionales). Pega ahí el texto de instalación.",
          "Despliega el servidor y luego presiona el botón de abajo."
        ]
      },
      copyText: "Copiar texto de instalación", showText: "Ver el texto",
      textHelp: "Este es el texto completo. No tiene clave de IA ni contraseña.",
      iCreated: "Ya creé el servidor",
      waitTitle: "Instalando",
      waitWaiting: "Esperando que tu servidor responda. Puede tardar unos minutos después de crearlo.",
      progress: "{n} de {total}: {label}",
      addressLabel: "Tu dirección", addressFound: "Encontramos tu dirección.",
      addressManual: "¿La página no la encuentra? Escribe la dirección que muestra la pantalla donde lo instalaste:",
      addressGo: "Usar esta dirección",
      addressBad: "Eso no parece una dirección.",
      readyTitle: "Tu VectoBots está listo",
      readyHelp: "Abre tu dirección y escribe tu código de reclamo. Luego elige una contraseña, agrega tu clave de IA y saluda.",
      openIt: "Abrir mi VectoBots", handoverLink: "Entregar a la persona dueña",
      stages: {
        starting: "Arrancando", hardening: "Cerrando el servidor con llave", downloading: "Descargando VectoBots",
        verifying: "Revisando la descarga", installing: "Instalando", naming: "Obteniendo tu dirección",
        starting_app: "Iniciando la app", certificate: "Obteniendo el candado seguro", ready: "Listo"
      },
      stuckTitle: "¿Algo salió mal?",
      tryAgain: "Intentar de nuevo", advanced: "Usar los pasos avanzados",
      fails: {
        declined: { t: "La empresa del servidor rechazó tu tarjeta.", d: "Usa otra tarjeta u otra empresa. No se instaló nada." },
        identity: { t: "La empresa del servidor pide una verificación de identidad extra.", d: "Puede tardar horas. Espera su correo o prueba otra empresa." },
        cutoff: { t: "El texto de instalación se cortó al pegarlo.", d: "Copia el texto completo otra vez y pégalo en una caja vacía." },
        small: { t: "El servidor es muy pequeño.", d: "Crea uno más grande (Recomendado o Studio) y pega el mismo texto." },
        failed_verify: { t: "No se pudo revisar la descarga.", d: "No se instaló nada. Intenta más tarde y reporta un problema si sigue pasando." },
        failed_name: { t: "El servicio de direcciones no respondió.", d: "No se adivinó nada. Espera unos minutos y crea el servidor otra vez." },
        failed_certificate: { t: "La dirección segura no estuvo lista a tiempo.", d: "El servidor está instalado. Espera unos minutos y abre la dirección otra vez." },
        failed: { t: "El instalador se detuvo.", d: "Intenta con un servidor nuevo, o usa los pasos avanzados." }
      },
      stageWord: "Lo que dijo el servidor: {word}",
      handoverTitle: "Entregar a la persona dueña",
      handoverHelp: "Nunca viste una clave, una tarjeta ni una clave de IA, y no hace falta. Envía a la persona dueña este mensaje.",
      handoverAddress: "Dirección", handoverCode: "Código de reclamo", handoverNone: "aún no se encuentra",
      handoverMsg: "Tu VectoBots está listo en {address}. Ábrelo y escribe este código de reclamo: {code}. Luego elige tu propia contraseña y agrega tu clave de IA. Yo nunca vi ninguna de las dos.",
      handoverCopy: "Copiar mensaje", handoverCodeType: "Escribe el código de reclamo que guardaste",
      footPrivacy: "Esta página corre en tu navegador. No usa analítica y no guarda nada salvo el avance de esta pestaña. Cuando existe un servidor, solo consulta ese servidor y el servicio de direcciones."
    }
  };

  var exported = {
    CONFIG: CONFIG, TEMPLATE: TEMPLATE, strings: strings, buildCloudInit: buildCloudInit, randomCode: randomCode,
    normalizeCode: normalizeCode, sha256Hex: sha256Hex, sha256Bytes: sha256Bytes, newInstallId: newInstallId,
    parseHash: parseHash, readStage: readStage, STAGES: STAGES, FAILS: FAILS, ALPHABET: ALPHABET, HOST_RE: HOST_RE,
    handoverMessage: handoverMessage
  };
  if (typeof module !== "undefined" && module.exports) module.exports = exported;
  if (typeof document === "undefined") return;

  // ============================ Browser part =================================================================
  var $app = document.getElementById("app");
  var $lang = document.getElementById("lang");
  var grv = function (b) { return (self.crypto || window.crypto).getRandomValues(b); };
  var SIZES = ["lite", "recommended", "studio"], COMPANIES = ["hetzner", "digitalocean", "vultr"];
  var STEP_NO = { size: 1, company: 2, claim: 3, create: 4, wait: 5, handover: 5 };

  var S = { lang: "en", step: "size", size: "recommended", company: "hetzner", other: false,
    code: "", typedCode: "", hash: "", saved: false, installId: "", address: "", stage: "", seen: false, copied: "",
    showFails: false, addrError: false };
  var pollTimer = 0, pollStarted = 0;

  function load() {
    try {
      var raw = sessionStorage.getItem("vecto-setup");
      if (raw) { var o = JSON.parse(raw); ["lang", "step", "size", "company", "other", "hash", "saved", "installId", "address"].forEach(function (k) { if (o[k] !== undefined) S[k] = o[k]; }); }
    } catch (e) { /* storage may be blocked; the page works without it */ }
  }
  function save() {
    try {
      sessionStorage.setItem("vecto-setup", JSON.stringify({ lang: S.lang, step: S.step, size: S.size, company: S.company, other: S.other,
        hash: S.hash, saved: S.saved, installId: S.installId, address: S.address }));
    } catch (e) { /* ignore */ }
  }
  function t(key, vars) {
    var parts = key.split("."), v = strings[S.lang], i;
    for (i = 0; i < parts.length && v; i++) v = v[parts[i]];
    if (v === undefined || v === null) { v = strings.en; for (i = 0; i < parts.length && v; i++) v = v[parts[i]]; }
    if (typeof v !== "string") return key;
    return v.replace(/\{(\w+)\}/g, function (m, n) { return vars && vars[n] !== undefined ? vars[n] : m; });
  }
  function h(tag, attrs) {
    var el = document.createElement(tag), i;
    for (var k in (attrs || {})) {
      var val = attrs[k];
      if (val === false || val === null || val === undefined) continue;
      if (k === "class") el.className = val;
      else if (k.slice(0, 2) === "on") el.addEventListener(k.slice(2), val);
      else if (k === "checked" || k === "disabled" || k === "hidden") el[k] = !!val;
      else el.setAttribute(k, val === true ? "" : val);
    }
    for (i = 2; i < arguments.length; i++) add(el, arguments[i]);
    return el;
  }
  function add(el, c) {
    if (c === null || c === undefined || c === false) return;
    if (Array.isArray(c)) { c.forEach(function (x) { add(el, x); }); return; }
    el.appendChild(typeof c === "string" ? document.createTextNode(c) : c);
  }
  function configured() {
    return URL_RE.test(String(CONFIG.releaseUrl).replace(/\/+$/, "")) && URL_RE.test(String(CONFIG.checkpointUrl).replace(/\/+$/, "")) && HEX64.test(String(CONFIG.installSha256));
  }
  function setupText() {
    if (!S.hash) return "";
    return buildCloudInit({ releaseUrl: CONFIG.releaseUrl, checkpointUrl: CONFIG.checkpointUrl, installSha256: CONFIG.installSha256,
      installId: S.installId, claimHash: S.hash,
      minVersion: VER_RE.test(String(CONFIG.minVersion || "")) ? CONFIG.minVersion : "" });
  }
  function copyText(text, tag) {
    var done = function () { S.copied = tag; draw(); setTimeout(function () { if (S.copied === tag) { S.copied = ""; draw(); } }, 1800); };
    if (navigator.clipboard && navigator.clipboard.writeText) { navigator.clipboard.writeText(text).then(done, function () { legacyCopy(text); done(); }); }
    else { legacyCopy(text); done(); }
  }
  function legacyCopy(text) {
    var ta = h("textarea", { style: "position:fixed;opacity:0;top:0;left:0" }); ta.value = text; document.body.appendChild(ta);
    ta.select(); try { document.execCommand("copy"); } catch (e) { /* ignore */ } ta.remove();
  }
  function go(step) { S.step = step; save(); draw(); window.scrollTo(0, 0); }
  function newCode() {
    S.code = randomCode(grv); S.saved = false; S.hash = "";
    S.installId = S.installId || newInstallId(grv);
    sha256Hex(normalizeCode(S.code)).then(function (hx) { S.hash = hx; save(); draw(); });
    save();
  }

  // ---- screens --------------------------------------------------------------------------------------------
  function bars() {
    var n = STEP_NO[S.step] || 1, els = [];
    for (var i = 1; i <= 5; i++) els.push(h("i", { class: i <= n ? "on" : "" }));
    return [h("div", { class: "eyebrow" }, t("stepOf", { n: n, total: 5 })), h("div", { class: "bars", "aria-hidden": "true" }, els)];
  }
  function navRow(back, nextLabel, nextFn, nextOk) {
    return h("div", { class: "row" },
      back ? h("button", { class: "btn", type: "button", onclick: function () { go(back); } }, t("back")) : null,
      h("span", { class: "grow" }),
      nextLabel ? h("button", { class: "btn primary", type: "button", disabled: nextOk === false, onclick: nextFn }, nextLabel) : null);
  }
  function optionList(name, ids, groupKey, current, onPick) {
    return h("div", { class: "opts", role: "radiogroup" }, ids.map(function (id) {
      var info = strings[S.lang][groupKey][id] || strings.en[groupKey][id];
      var input = h("input", { type: "radio", name: name, value: id, checked: current === id, onchange: function () { onPick(id); } });
      return h("label", { class: "opt" }, input, h("span", { class: "body" },
        h("span", { class: "name" }, info.name),
        info.spec ? h("span", { class: "spec" }, info.spec) : null,
        h("span", { class: "fit" }, info.fit || info.note)));
    }));
  }
  function screenSize() {
    return h("div", null, bars(), h("h1", null, t("title")), h("p", { class: "lead" }, t("lead")),
      h("h2", null, t("sizeTitle")), h("p", { class: "small" }, t("sizeHelp")),
      optionList("size", SIZES, "sizes", S.size, function (id) { S.size = id; save(); }),
      h("p", { class: "note" }, t("sizeNote")),
      h("label", { class: "check" }, h("input", { type: "checkbox", checked: S.other, onchange: function (e) { S.other = e.target.checked; save(); draw(); } }),
        h("span", null, h("b", null, t("forOther")), h("br"), h("span", { class: "small" }, t("forOtherHelp")))),
      navRow(null, t("next"), function () { go("company"); }));
  }
  function screenCompany() {
    return h("div", null, bars(), h("h1", null, t("companyTitle")), h("p", { class: "lead" }, t("companyHelp")),
      optionList("company", COMPANIES, "companies", S.company, function (id) { S.company = id; save(); }),
      h("p", { class: "note" }, t("companyNote")),
      navRow("size", t("next"), function () { if (!S.code) newCode(); go("claim"); }));
  }
  function screenClaim() {
    if (!S.code) newCode();
    var groups = S.code.split("-").map(function (g) { return h("span", null, g); });
    return h("div", null, bars(), h("h1", null, t("claimTitle")), h("p", { class: "lead" }, t("claimHelp")),
      h("div", { class: "code", "aria-label": S.code }, groups),
      h("div", { class: "row" }, h("button", { class: "btn", type: "button", onclick: function () { copyText(S.code, "code"); } }, S.copied === "code" ? t("copied") : t("copy"))),
      h("label", { class: "check" }, h("input", { type: "checkbox", checked: S.saved, onchange: function (e) { S.saved = e.target.checked; save(); draw(); } }), h("span", null, t("claimSaved"))),
      h("p", { class: "note" }, t("claimNote")),
      navRow("company", t("next"), function () { go("create"); }, S.saved && !!S.hash));
  }
  function screenCreate() {
    var ok = configured(), text = "", err = false;
    if (ok) { try { text = setupText(); } catch (e) { err = true; } }
    var company = t("companies." + S.company + ".name");
    var size = t("sizes." + S.size + ".name") + " (" + t("sizes." + S.size + ".spec") + ")";
    var guide = strings[S.lang].guides[S.company] || strings.en.guides[S.company];
    return h("div", null, bars(), h("h1", null, t("createTitle")), h("p", { class: "lead" }, t("createHelp", { company: company })),
      !ok || err ? h("div", { class: "banner" }, t("notConfigured")) : null,
      h("ol", { class: "steps" }, guide.map(function (s) { return h("li", null, s.replace("{size}", size)); })),
      h("p", { class: "small", style: "margin-top:.75rem" }, t("guideChecked", { date: CONFIG.guideDate }), " ",
        h("a", { href: CONFIG.reportUrl, rel: "noopener" }, t("reportProblem"))),
      h("div", { class: "row" }, h("button", { class: "btn primary", type: "button", disabled: !text, onclick: function () { copyText(text, "text"); } }, S.copied === "text" ? t("copied") : t("copyText"))),
      h("details", null, h("summary", null, t("showText")), h("p", { class: "small", style: "margin-top:.5rem" }, t("textHelp")), h("pre", { class: "text" }, text || "…")),
      h("div", { class: "row" }, h("button", { class: "btn", type: "button", onclick: function () { go("claim"); } }, t("back")), h("span", { class: "grow" }),
        h("button", { class: "btn", type: "button", disabled: !text, onclick: function () { go("wait"); startPolling(); } }, t("iCreated"))));
  }
  function failCard(id) {
    var f = strings[S.lang].fails[id] || strings.en.fails[id];
    return h("div", { class: "fail" }, h("b", null, f.t), h("p", null, f.d),
      h("div", { class: "row", style: "margin-top:0" },
        h("button", { class: "btn", type: "button", onclick: function () { S.showFails = false; S.stage = ""; go("create"); } }, t("tryAgain")),
        h("a", { class: "btn ghost", href: CONFIG.docsUrl, rel: "noopener" }, t("advanced"))));
  }
  function screenWait() {
    var idx = STAGES.indexOf(S.stage), isFail = FAILS.indexOf(S.stage) !== -1, ready = S.stage === "ready";
    var label = idx >= 0 ? t("stages." + S.stage) : "";
    var body = [bars(), h("h1", null, ready ? t("readyTitle") : t("waitTitle"))];
    if (ready) {
      body.push(h("p", { class: "lead" }, t("readyHelp")),
        h("div", { class: "row", style: "margin-top:0" },
          h("a", { class: "btn primary", href: "https://" + S.address, rel: "noopener" }, t("openIt")),
          h("button", { class: "btn", type: "button", onclick: function () { go("handover"); } }, t("handoverLink"))));
    } else if (isFail) {
      body.push(failCard(S.stage), h("p", { class: "small", style: "margin-top:.75rem" }, t("stageWord", { word: S.stage })));
    } else {
      body.push(h("div", { class: "status" }, h("span", { class: "dot" }), S.seen && label ? t("progress", { n: idx + 1, total: STAGES.length, label: label }) : t("waitWaiting")),
        h("div", { class: "meter", role: "progressbar", "aria-valuemin": "0", "aria-valuemax": "100", "aria-valuenow": String(S.seen ? Math.round((idx + 1) / STAGES.length * 100) : 0) },
          h("b", { style: "width:" + (S.seen ? Math.round((idx + 1) / STAGES.length * 100) : 3) + "%" })));
    }
    if (S.address) body.push(h("dl", { class: "kv" }, h("dt", null, t("addressLabel")), h("dd", null, S.address)));
    if (!S.address && !ready) {
      var inp = h("input", { class: "field", id: "addr", type: "text", autocomplete: "off", autocapitalize: "none", spellcheck: "false", placeholder: "x7k2q.example.com" });
      body.push(h("label", { class: "lbl", for: "addr" }, t("addressManual")), inp,
        S.addrError ? h("p", { class: "small", style: "color:var(--danger);margin-top:.375rem" }, t("addressBad")) : null,
        h("div", { class: "row", style: "margin-top:.5rem" }, h("button", { class: "btn", type: "button", onclick: function () {
          var v = inp.value.trim().toLowerCase().replace(/^https?:\/\//, "").replace(/\/.*$/, "");
          if (!HOST_RE.test(v)) { S.addrError = true; draw(); return; }
          S.addrError = false; S.address = v; save(); poll(); draw();
        } }, t("addressGo"))));
    }
    if (!ready) {
      body.push(h("details", { open: S.showFails || null }, h("summary", { onclick: function () { S.showFails = !S.showFails; } }, t("stuckTitle")),
        h("div", null, ["declined", "identity", "cutoff", "small"].map(failCard))));
    }
    body.push(h("div", { class: "row" }, h("button", { class: "btn", type: "button", onclick: function () { go("create"); } }, t("back"))));
    return h("div", null, body);
  }
  function screenHandover() {
    // The code is kept only in memory. After a reload the helper types it again (it is not in browser storage).
    var shown = function () { return S.code || S.typedCode || "…"; };
    var box = h("div", { class: "msgbox" }, handoverMessage(t, S.address, shown()));
    var codeCell = S.code ? S.code : h("input", { class: "field", id: "hcode", type: "text", autocomplete: "off", autocapitalize: "characters", spellcheck: "false",
      placeholder: t("handoverCodeType"), value: S.typedCode, oninput: function (e) { S.typedCode = e.target.value.trim().toUpperCase(); box.textContent = handoverMessage(t, S.address, shown()); } });
    return h("div", null, bars(), h("h1", null, t("handoverTitle")), h("p", { class: "lead" }, t("handoverHelp")),
      h("dl", { class: "kv" }, h("dt", null, t("handoverAddress")), h("dd", null, S.address || t("handoverNone")),
        h("dt", null, t("handoverCode")), h("dd", null, codeCell)),
      box,
      h("div", { class: "row" }, h("button", { class: "btn primary", type: "button", onclick: function () { copyText(box.textContent, "msg"); } }, S.copied === "msg" ? t("copied") : t("handoverCopy"))),
      navRow("wait", null, null));
  }

  function draw() {
    document.documentElement.lang = S.lang;
    document.title = t("title");
    $lang.textContent = "";
    ["en", "es"].forEach(function (l) {
      $lang.appendChild(h("button", { type: "button", "aria-pressed": S.lang === l ? "true" : "false", onclick: function () { S.lang = l; save(); draw(); } }, strings[l].langName));
    });
    var screens = { size: screenSize, company: screenCompany, claim: screenClaim, create: screenCreate, wait: screenWait, handover: screenHandover };
    var scr = (screens[S.step] || screenSize)();
    var foot = h("div", { class: "foot" }, h("span", null, t("footPrivacy")),
      h("button", { type: "button", onclick: function () { stopPolling(); try { sessionStorage.removeItem("vecto-setup"); } catch (e) { /* ignore */ }
        S.step = "size"; S.code = ""; S.hash = ""; S.saved = false; S.address = ""; S.stage = ""; S.seen = false; S.installId = ""; draw(); } }, t("startOver")));
    var ae = document.activeElement, keepId = ae && ae.id;
    $app.textContent = "";
    $app.appendChild(h("div", { class: "card" }, S.step === "size" && !configured() ? h("div", { class: "banner" }, t("notConfigured")) : null,
      scr));
    $app.appendChild(foot);
    if (keepId) { var again = document.getElementById(keepId); if (again) again.focus(); }
  }

  // ---- watching the server -------------------------------------------------------------------------------------
  function stopPolling() { if (pollTimer) { clearInterval(pollTimer); pollTimer = 0; } }
  function startPolling() { stopPolling(); pollStarted = Date.now(); poll(); pollTimer = setInterval(poll, 5000); }
  function poll() {
    if (S.step !== "wait" && S.step !== "handover") return;
    if (!S.address && configured() && S.installId) {
      fetch(String(CONFIG.checkpointUrl).replace(/\/+$/, "") + "/v1/lookup/" + S.installId, { cache: "no-store" })
        .then(function (r) { return r.ok ? r.json() : null; })
        .then(function (j) { if (j && typeof j.host === "string" && HOST_RE.test(j.host)) { S.address = j.host; save(); draw(); } })   // "host" is the full address; "name" is only the short label
        .catch(function () { /* not assigned yet */ });
    }
    if (!S.address) return;
    fetch("https://" + S.address + "/setup-status", { cache: "no-store" })
      .then(function (r) { return r.ok ? r.json() : null; })
      .then(function (j) {
        var w = readStage(j);
        if (!w) return;
        var changed = w !== S.stage || !S.seen;
        S.stage = w; S.seen = true;
        if (w === "ready" || FAILS.indexOf(w) !== -1) stopPolling();
        if (changed) draw();
      })
      .catch(function () { /* the server is not answering yet */ });
  }

  // ---- start ---------------------------------------------------------------------------------------------------
  var savedLang = "";
  try { var sv = sessionStorage.getItem("vecto-setup"); if (sv) savedLang = JSON.parse(sv).lang || ""; } catch (e) { /* ignore */ }
  load();
  var p = parseHash(location.hash);
  if (p.lang === "es" || p.lang === "en") S.lang = p.lang;
  else if (!savedLang) S.lang = (navigator.language || "en").slice(0, 2) === "es" ? "es" : "en";
  if (location.hash && history.replaceState) { history.replaceState(null, "", location.pathname + location.search); }  // keep the address bar clean
  if (S.step === "wait") startPolling();
  draw();
})();
