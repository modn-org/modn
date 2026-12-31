export const ROW_HEIGHT = 20;

export class FakeNode {
  constructor(tag) {
    this.tagName = String(tag).toUpperCase();
    this.children = [];
    this.parentNode = null;
    this.className = '';
    this.dataset = {};
    this.attributes = {};
    this.listeners = new Map();
    this.hidden = false;
    this.disabled = false;
    this.type = '';
    this.title = '';
    this.value = '';
    this._text = '';
    this.style = { setProperty() {} };
    const tokenList = () => this.className.split(/\s+/).filter(Boolean);
    this.classList = {
      add: (...names) => {
        const tokens = tokenList();
        for (const name of names) {
          if (!tokens.includes(name)) {
            tokens.push(name);
          }
        }
        this.className = tokens.join(' ');
      },
      remove: (...names) => {
        this.className = tokenList()
          .filter((token) => !names.includes(token))
          .join(' ');
      },
      toggle: (name, force) => {
        const present = tokenList().includes(name);
        const wanted = force === undefined ? !present : force;
        if (wanted) {
          this.classList.add(name);
        } else {
          this.classList.remove(name);
        }
        return wanted;
      },
      contains: (name) => tokenList().includes(name),
    };
  }

  get id() {
    return this.attributes.id || '';
  }

  set id(value) {
    this.setAttribute('id', value);
  }

  get textContent() {
    if (this.children.length === 0) {
      return this._text;
    }
    return this._text + this.children.map((child) => child.textContent).join('');
  }

  set textContent(value) {
    for (const child of this.children) {
      child.parentNode = null;
    }
    this.children = [];
    this._text = value === null || value === undefined ? '' : String(value);
  }

  get lastElementChild() {
    return this.children[this.children.length - 1] || null;
  }

  get childElementCount() {
    return this.children.length;
  }

  get isConnected() {
    let node = this;
    while (node.parentNode) {
      node = node.parentNode;
    }
    return globalThis.document && node === globalThis.document.body;
  }

  append(...nodes) {
    for (const node of nodes) {
      this.appendChild(node);
    }
  }

  appendChild(node) {
    if (node.parentNode) {
      node.parentNode.children = node.parentNode.children.filter((child) => child !== node);
    }
    node.parentNode = this;
    this.children.push(node);
    return node;
  }

  insertBefore(node, next) {
    if (this.contains(globalThis.document?.activeElement) && node.contains(document.activeElement)) {
      document.activeElement.blur();
    }
    this.appendChild(node);
    if (next) {
      this.children.pop();
      this.children.splice(this.children.indexOf(next), 0, node);
    }
    return node;
  }

  replaceChildren(...nodes) {
    if (this.contains(globalThis.document?.activeElement)) {
      globalThis.document.activeElement.blur();
    }
    for (const child of this.children) {
      child.parentNode = null;
    }
    this.children = [];
    this._text = '';
    this.scrollTop = 0;
    this.append(...nodes);
  }

  remove() {
    if (this.parentNode) {
      this.parentNode.children = this.parentNode.children.filter((child) => child !== this);
      this.parentNode = null;
    }
  }

  contains(node) {
    let current = node;
    while (current) {
      if (current === this) {
        return true;
      }
      current = current.parentNode;
    }
    return false;
  }

  setAttribute(name, value) {
    this.attributes[name] = String(value);
  }

  getAttribute(name) {
    return Object.prototype.hasOwnProperty.call(this.attributes, name)
      ? this.attributes[name]
      : null;
  }

  removeAttribute(name) {
    delete this.attributes[name];
  }

  addEventListener(type, listener) {
    const list = this.listeners.get(type) || [];
    list.push(listener);
    this.listeners.set(type, list);
  }

  removeEventListener(type, listener) {
    const list = this.listeners.get(type) || [];
    this.listeners.set(type, list.filter((entry) => entry !== listener));
  }

  focus(options = {}) {
    if (globalThis.document) {
      globalThis.document.activeElement = this;
      globalThis.document.focusScrolled = options.preventScroll !== true;
    }
  }

  get offsetTop() {
    return this.parentNode ? this.parentNode.children.indexOf(this) * ROW_HEIGHT : 0;
  }

  blur() {
    if (globalThis.document && globalThis.document.activeElement === this) {
      globalThis.document.activeElement = globalThis.document.body;
    }
  }

  click() {
    if (this.disabled) {
      return;
    }
    const event = { type: 'click', target: this };
    for (const listener of [...(this.listeners.get('click') || [])]) {
      listener.call(this, event);
    }
  }

  querySelector(selector) {
    return this.querySelectorAll(selector)[0] || null;
  }

  querySelectorAll(selector) {
    const matches = matcher(selector);
    const found = [];
    const visit = (node) => {
      for (const child of node.children) {
        if (matches(child)) {
          found.push(child);
        }
        visit(child);
      }
    };
    visit(this);
    return found;
  }
}

function matcher(selector) {
  if (selector.startsWith('.')) {
    const className = selector.slice(1);
    return (node) => node.className.split(/\s+/).includes(className);
  }
  if (selector.startsWith('#')) {
    const id = selector.slice(1);
    return (node) => node.id === id;
  }
  return () => false;
}

export function installDom() {
  const body = new FakeNode('body');
  const document = {
    body,
    activeElement: body,
    createElement(tag) {
      return new FakeNode(tag);
    },
    getElementById(id) {
      const matches = (node) => node !== body && node.id === id;
      const visit = (node) => {
        for (const child of node.children) {
          if (matches(child)) {
            return child;
          }
          const deeper = visit(child);
          if (deeper) {
            return deeper;
          }
        }
        return null;
      };
      return visit(body);
    },
    addEventListener() {},
    removeEventListener() {},
  };
  globalThis.document = document;
  const resized = new Map();
  globalThis.ResizeObserver = class {
    static active = resized;
    constructor(callback) {
      this.callback = callback;
    }
    observe(target) {
      resized.set(target, this.callback);
    }
    disconnect() {
      for (const [target, callback] of resized) {
        if (callback === this.callback) {
          resized.delete(target);
        }
      }
    }
  };
  globalThis.Node = FakeNode;
  return document;
}

const CLI_QUERY_OPS = new Set([
  'list_games',
  'list_installations',
  'list_packages',
  'catalog',
  'browse',
  'plan_install',
  'load_media',
  'load_collection_image',
  'load_thumbnails',
  'set_pin',
  'recover',
  'collection_suggestion',
  'list_collections',
  'featured_collection',
  'decline_collection',
  'history',
  'detect_games',
  'activate_game',
  'play',
  'fomod_installer',
  'diagnostics',
  'apply_profile',
  'list_conflicts',
  'check_health',
  'online_source',
  'search_online',
  'online_categories',
  'online_mod',
  'load_online_images',
  'list_profiles',
  'create_profile',
  'plan_profile_order',
  'plan_profile_switch',
  'enable_mod',
  'set_profile_order',
  'bucket_status',
  'cache_status',
  'nexus_auth_status',
  'nexus_auth_clear',
]);

const CLI_WRITE_OPS = new Set([
  'install_archive',
  'install_mod',
  'uninstall',
  'update',
  'undo',
  'install_collection',
  'import_pack',
  'install_fomod',
  'install_nxm_direct',
  'review_online',
  'change_online',
  'adopt_catalog',
  'switch_profile',
  'update_main_bucket',
  'nexus_auth_login',
  'install_update',
]);

const THEME_OPS = {
  list: 'list_themes',
  resolve: 'resolve_theme',
  select: 'select_theme',
  reset: 'reset_theme',
  import: 'import_theme',
};

const NXM_OPS = {
  take_links: 'take_nxm_links',
  resolve: 'resolve_nxm',
  plan_direct: 'plan_nxm_direct',
  dismiss: 'dismiss_nxm',
  handler_status: 'nxm_handler_status',
  set_handler: 'set_nxm_handler',
};

const HOST_OPS = new Set([
  'pick_archive',
  'pick_pack',
  'add_game',
  'remove_game',
  'copy_diagnostics',
  'open_log_folder',
  'open_link',
  'set_appearance',
  'auto_images',
  'set_auto_images',
  'cancel_thumbnails',
  'cancel_run',
  'delete_profile',
  'disable_mod',
  'repair_mod',
  'prune_cache',
  'update_settings',
  'set_update_settings',
  'check_for_update',
]);

function resolvedCommand(command, args, op) {
  if (command === 'cli_write') {
    if (!CLI_WRITE_OPS.has(op)) {
      throw new Error(`Invalid cli_write op: ${op}`);
    }
    if (typeof args.runId !== 'string' || args.runId.length === 0) {
      throw new Error(`cli_write op ${op} requires non-empty runId`);
    }
    return op;
  }
  if (args.runId !== undefined) {
    throw new Error(`Domain command ${command} op ${op} must not pass runId`);
  }
  if (command === 'cli_query' && CLI_QUERY_OPS.has(op)) return op;
  if (command === 'theme' && Object.hasOwn(THEME_OPS, op)) return THEME_OPS[op];
  if (command === 'nxm' && Object.hasOwn(NXM_OPS, op)) return NXM_OPS[op];
  if (command === 'host' && HOST_OPS.has(op)) return op;
  throw new Error(`Invalid domain call: command=${command}, op=${op}`);
}

function unpackDomainCall(command, args) {
  if (!args || typeof args !== 'object' || !args.request || typeof args.request.op !== 'string') {
    throw new Error(`Invalid domain call payload for command=${command}`);
  }
  const { op, installation, approvals, ...rest } = args.request;
  const legacyCommand = resolvedCommand(command, args, op);
  const flat = { ...rest };
  if (installation && typeof installation === 'object') {
    flat.gameId = installation.gameId;
    flat.path = installation.path;
  }
  if (approvals && typeof approvals === 'object') {
    flat.allowNativeInjector = approvals.allowNativeInjector;
    flat.allowExecutables = approvals.allowExecutables;
  }
  if (args.runId !== undefined) {
    flat.runId = args.runId;
  }
  return { command: legacyCommand, args: flat };
}

export function installWindow({ invoke = async () => ({}), listen = async () => () => {}, raw = false } = {}) {
  const timers = new Map();
  let nextTimer = 1;
  let nextRun = 1;
  const dispatch = raw
    ? invoke
    : (command, args) => {
        const unpacked = unpackDomainCall(command, args);
        return invoke(unpacked.command, unpacked.args);
      };
  const window = {
    __TAURI__: { core: { invoke: dispatch }, event: { listen } },
    crypto: { randomUUID: () => `run-${nextRun++}` },
    setTimeout(callback) {
      const id = nextTimer++;
      timers.set(id, callback);
      return id;
    },
    clearTimeout(id) {
      timers.delete(id);
    },
    location: { hash: '' },
    history: {
      replaceState(_state, _title, url) {
        window.location.hash = url;
      },
    },
  };
  globalThis.window = window;
  return { window, timers };
}

export function deferred() {
  let resolve;
  let reject;
  const promise = new Promise((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

export function fire(node, type, detail = {}) {
  for (const listener of [...(node.listeners.get(type) || [])]) {
    listener({ type, target: node, ...detail });
  }
}

export async function flush(rounds = 20) {
  for (let index = 0; index < rounds; index += 1) {
    await Promise.resolve();
  }
}

export function find(root, predicate) {
  if (predicate(root)) {
    return root;
  }
  for (const child of root.children) {
    const found = find(child, predicate);
    if (found) {
      return found;
    }
  }
  return null;
}

export function findByTestId(root, testId) {
  return find(root, (node) => node.dataset && node.dataset.testid === testId);
}

export function findAllByClass(root, className) {
  return allByClass(root, className);
}

function allByClass(root, className) {
  const found = [];
  if (root.className.split(/\s+/).includes(className)) {
    found.push(root);
  }
  for (const child of root.children) {
    found.push(...allByClass(child, className));
  }
  return found;
}

export function toastHost() {
  return globalThis.document.getElementById('modn-toasts');
}

export function lastToast() {
  const host = toastHost();
  return host ? host.lastElementChild : null;
}
