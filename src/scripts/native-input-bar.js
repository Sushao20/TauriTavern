// Syncs the web chat input (#send_textarea / #send_form) with the native iOS Liquid Glass input island.
import { subscribeWindowSnapshot } from './util/window-layout.js';

let invoke = null;
let active = false;
let scheduled = false;
let lastObservedWebText = '';
let lastPublishedKey = null;

const IGNORED_BODY_IDS = new Set([
    'sheld',
    'top-settings-holder',
    'bg1',
    'preloader',
    'top-bar',
    'character_context_menu',
    'options',
    'extensionsMenu',
    'secrets_datalists',
]);

function isAnyDrawerOpen() {
    return Boolean(document.querySelector('#top-settings-holder > .drawer > .drawer-content.openDrawer'));
}

function isOtherInputFocused() {
    const activeEl = document.activeElement;
    if (!(activeEl instanceof HTMLElement)) return false;
    if (activeEl.id === 'send_textarea') return false;
    return activeEl.matches('textarea, input, [contenteditable="true"]');
}

function hasBlockingBottomOverlay() {
    if (document.querySelector(':modal')) return true;

    for (const popup of document.querySelectorAll('.popup, .dialogue_popup, .shadow_popup')) {
        if (popup instanceof HTMLElement && popup.checkVisibility()) {
            return true;
        }
    }

    const minWidth = window.innerWidth * 0.5;
    const minHeight = window.innerHeight * 0.25;
    const bottomEdge = window.innerHeight - 96;

    for (const child of document.body.children) {
        if (!(child instanceof HTMLElement)) continue;
        if (IGNORED_BODY_IDS.has(child.id)) continue;
        const tag = child.tagName;
        if (tag === 'SCRIPT' || tag === 'STYLE' || tag === 'LINK' || tag === 'TEMPLATE') continue;
        if (!child.checkVisibility()) continue;

        const style = getComputedStyle(child);
        if (style.position !== 'fixed' && style.position !== 'absolute') continue;

        const rect = child.getBoundingClientRect();
        if (rect.width >= minWidth && rect.height >= minHeight && rect.bottom >= bottomEdge) {
            return true;
        }
    }

    return false;
}

function isGenerating() {
    const mesStop = document.getElementById('mes_stop');
    if (!mesStop) return false;
    return getComputedStyle(mesStop).display !== 'none';
}

function scheduleSync(includeText) {
    if (!active || scheduled) return;
    scheduled = true;
    requestAnimationFrame(() => {
        scheduled = false;
        publishState(includeText).catch(error => console.warn('[TauriTavern] Native input bar:', error));
    });
}

async function publishState(includeText) {
    if (!invoke || !active) return;
    const textarea = document.getElementById('send_textarea');
    const currentText = textarea instanceof HTMLTextAreaElement ? textarea.value : '';
    const textChangedExternally = currentText !== lastObservedWebText;
    if (textChangedExternally) {
        lastObservedWebText = currentText;
    }

    const payload = {
        text: (includeText || textChangedExternally) ? currentText : null,
        placeholder: (textarea instanceof HTMLTextAreaElement && textarea.placeholder)
            ? textarea.placeholder
            : '输入想发送的消息，或输入 /? 获取帮助',
        generating: isGenerating(),
        visible: !isAnyDrawerOpen() && !isOtherInputFocused() && !hasBlockingBottomOverlay(),
    };

    const key = JSON.stringify(payload);
    if (key === lastPublishedKey) return;
    lastPublishedKey = key;
    try {
        await invoke('set_input_bar_state', { state: payload });
    } catch (error) {
        if (lastPublishedKey === key) lastPublishedKey = null;
        throw error;
    }
}

function syncTextToWeb(text) {
    const textarea = document.getElementById('send_textarea');
    if (!(textarea instanceof HTMLTextAreaElement)) return;
    if (textarea.value === text) return;
    lastObservedWebText = text;
    textarea.value = text;
    textarea.dispatchEvent(new Event('input', { bubbles: true }));
}

function handleNativeAction(detail) {
    const action = detail?.action;
    if (!action) return;

    if (action === 'send') {
        if (typeof detail.text === 'string') {
            syncTextToWeb(detail.text);
        }
        document.getElementById('send_but')?.click();
        scheduleSync(true);
        return;
    }

    if (action === 'stop') {
        document.getElementById('mes_stop')?.click();
        scheduleSync(false);
        return;
    }

    const selectorMap = {
        attach: '#file_form_input',
        author_note: '#option_toggle_AN',
        bookmark: '#option_new_bookmark',
        regenerate: '#option_regenerate',
        continue: '#option_continue',
        impersonate: '#option_impersonate',
        delete: '#option_delete_mes',
        new_chat: '#option_start_new_chat',
        manage_chats: '#option_select_chat',
        wand: '#extensionsMenuButton',
    };

    const targetSelector = selectorMap[action];
    if (targetSelector) {
        document.querySelector(targetSelector)?.click();
    }
}

export function installNativeInputBar(context) {
    invoke = context.safeInvoke;

    subscribeWindowSnapshot((snapshot) => {
        const isFloatingTop = snapshot.drawerBar?.edge === 'top';
        active = isFloatingTop;
        if (active) {
            document.documentElement.dataset.ttNativeInput = 'true';
            scheduleSync(true);
        } else {
            delete document.documentElement.dataset.ttNativeInput;
        }
    });

    window.addEventListener('tt-input-bar-text', (event) => {
        syncTextToWeb(event.detail?.text ?? '');
    });

    window.addEventListener('tt-input-bar-action', (event) => {
        handleNativeAction(event.detail);
    });

    const observer = new MutationObserver(() => scheduleSync(false));
    const attachObservers = () => {
        const textarea = document.getElementById('send_textarea');
        if (textarea) {
            textarea.addEventListener('input', () => scheduleSync(false));
        }
        observer.observe(document.body, {
            childList: true,
            subtree: true,
            attributes: true,
            attributeFilter: ['style', 'class', 'hidden', 'open', 'placeholder', 'data-generating'],
        });
        document.addEventListener('focusin', () => scheduleSync(false));
        document.addEventListener('focusout', () => scheduleSync(false));
    };

    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', attachObservers, { once: true });
    } else {
        attachObservers();
    }
}
