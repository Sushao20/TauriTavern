// Syncs the web chat input (#send_textarea / #send_form) with the native iOS Liquid Glass input island.
import { subscribeWindowSnapshot } from './util/window-layout.js';

let invoke = null;
let active = false;
let scheduled = false;
let lastObservedWebText = '';
let lastPublishedKey = null;

function isAnyDrawerOpen() {
    return Boolean(document.querySelector('#top-settings-holder > .drawer > .drawer-content.openDrawer'));
}

function isChatEditorFocused() {
    const activeEl = document.activeElement;
    if (!(activeEl instanceof HTMLElement)) return false;
    return Boolean(activeEl.closest('#chat') && activeEl.matches('textarea, input, [contenteditable="true"]'));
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
        visible: !document.querySelector(':modal') && !isAnyDrawerOpen() && !isChatEditorFocused(),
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
        const mesStop = document.getElementById('mes_stop');
        const sendForm = document.getElementById('send_form');
        const topHolder = document.getElementById('top-settings-holder');
        if (textarea) {
            observer.observe(textarea, { attributes: true, attributeFilter: ['placeholder'] });
            textarea.addEventListener('input', () => scheduleSync(false));
        }
        if (mesStop) {
            observer.observe(mesStop, { attributes: true, attributeFilter: ['style', 'class'] });
        }
        if (sendForm) {
            observer.observe(sendForm, { attributes: true, attributeFilter: ['class'] });
        }
        if (topHolder) {
            observer.observe(topHolder, { subtree: true, attributes: true, attributeFilter: ['class'] });
        }
        observer.observe(document.body, { childList: true, attributes: true, attributeFilter: ['data-generating'] });
        document.addEventListener('focusin', () => scheduleSync(false));
        document.addEventListener('focusout', () => scheduleSync(false));
    };

    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', attachObservers, { once: true });
    } else {
        attachObservers();
    }
}
