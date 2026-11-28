//! Interface text in English or Portuguese.
//!
//! The English text is the key: `tr("Save")` returns "Guardar" when the
//! interface is in Portuguese, and the English text itself otherwise (or
//! when a string has no translation yet). `trf` fills `{0}`, `{1}`... in.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use crate::config::Language;

static PORTUGUESE: AtomicBool = AtomicBool::new(false);

/// Sets the interface language. `System` follows the Windows display language.
pub fn set_language(lang: Language) {
    let pt = match lang {
        Language::Portuguese => true,
        Language::English => false,
        Language::System => system_is_portuguese(),
    };
    PORTUGUESE.store(pt, Ordering::Relaxed);
}

pub fn is_portuguese() -> bool {
    PORTUGUESE.load(Ordering::Relaxed)
}

#[cfg(windows)]
fn system_is_portuguese() -> bool {
    // Primary language id 0x16 = Portuguese (Portugal and Brazil).
    let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
    id & 0x3ff == 0x16
}

#[cfg(not(windows))]
fn system_is_portuguese() -> bool {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|v| std::env::var(v).ok())
        .find(|v| !v.is_empty())
        .is_some_and(|v| v.starts_with("pt"))
}

fn table() -> &'static HashMap<&'static str, &'static str> {
    static T: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    T.get_or_init(|| PT.iter().copied().collect())
}

pub fn tr(en: &'static str) -> &'static str {
    if is_portuguese() {
        table().get(en).copied().unwrap_or(en)
    } else {
        en
    }
}

/// `tr`, then `{0}`, `{1}`... replaced by `args`.
pub fn trf(en: &'static str, args: &[&dyn std::fmt::Display]) -> String {
    let mut s = tr(en).to_string();
    for (i, a) in args.iter().enumerate() {
        s = s.replace(&format!("{{{i}}}"), &a.to_string());
    }
    s
}

/// English -> Portuguese (Portugal).
static PT: &[(&str, &str)] = &[
    ("(no machine connected)", "(nenhuma máquina ligada)"),
    ("(not connected automatically)", "(não liga automaticamente)"),
    ("A machine is set to the same input as this PC.", "Há uma máquina na mesma entrada que este PC."),
    ("A monitor showing another machine disappears from Windows until it comes back. Forget the ones you no longer use.", "Um monitor a mostrar outra máquina desaparece do Windows até voltar. Esqueça os que já não usa."),
    ("Above", "Em cima"),
    ("Add", "Adicionar"),
    ("Add a machine below, then drag it next to this PC.", "Adicione uma máquina abaixo e arraste-a para junto deste PC."),
    ("Add a machine by hand", "Adicionar uma máquina manualmente"),
    ("Add machine", "Adicionar máquina"),
    ("Address", "Endereço"),
    ("Administrator mode", "Modo de administrador"),
    ("All releases", "Todas as versões"),
    ("Also add a desktop shortcut", "Adicionar também um atalho no ambiente de trabalho"),
    ("Attach deskbridge.log when reporting a problem.", "Anexe o deskbridge.log quando reportar um problema."),
    ("Automatic installs wait while the keyboard and mouse are on another machine. Updates are downloaded from this project's GitHub releases and checked against the release's SHA-256 checksum before they replace the app.", "As instalações automáticas esperam enquanto o teclado e o rato estão noutra máquina. As atualizações são descarregadas das versões do projeto no GitHub e verificadas com o checksum SHA-256 antes de substituírem a aplicação."),
    ("Before adding, check that the fingerprint matches the one shown on that PC's Machines tab. Add each PC on the other one too.", "Antes de adicionar, confirme que a impressão digital é igual à mostrada no separador Máquinas desse PC. Adicione cada PC no outro também."),
    ("Below", "Em baixo"),
    ("Bottom", "Em baixo"),
    ("Bug reports", "Reportar problemas"),
    ("Cancel", "Cancelar"),
    ("Capabilities", "Capacidades"),
    ("Check for updates automatically (at start and every 6 hours)", "Procurar atualizações automaticamente (ao iniciar e a cada 6 horas)"),
    ("Check now", "Procurar agora"),
    ("Checking GitHub for a new release...", "A procurar uma nova versão no GitHub..."),
    ("Clear", "Limpar"),
    ("Clear finished", "Limpar concluídas"),
    ("Closing the window keeps DeskBridge running in the tray. Quit it from the tray menu.", "Fechar a janela mantém o DeskBridge a correr na área de notificação. Para sair, use o menu do ícone."),
    ("Connect", "Ligar"),
    ("Connected to {0}", "Ligado a {0}"),
    ("Connected to {0}, DeskBridge {1}", "Ligado a {0}, DeskBridge {1}"),
    ("Connecting to {0}...", "A ligar a {0}..."),
    ("Copied files up to", "Ficheiros copiados até"),
    ("Copy", "Copiar"),
    ("Copy the clipboard (text and copied files)", "Copiar a área de transferência (texto e ficheiros copiados)"),
    ("Current input not readable (DDC/CI off, or the monitor is busy switching)", "Não foi possível ler a entrada atual (DDC/CI desligado, ou o monitor está a mudar)"),
    ("DeskBridge is running as administrator.", "O DeskBridge está a correr como administrador."),
    ("Desktop shortcut", "Atalho no ambiente de trabalho"),
    ("Download size: {0} MB", "Tamanho da transferência: {0} MB"),
    ("Downloading and installing {0}. DeskBridge will restart.", "A descarregar e instalar a {0}. O DeskBridge vai reiniciar."),
    ("Drag each machine to the side of this PC's screens where it sits. Moving the mouse off that edge switches to it. Machines under \"Hotkey only\" are reached with the hotkey or the buttons below.", "Arraste cada máquina para o lado dos ecrãs deste PC onde ela está. Levar o rato para fora dessa margem muda para ela. As máquinas em \"Só atalho\" são alcançadas com o atalho ou com os botões abaixo."),
    ("Driven by another PC", "Controlado por outro PC"),
    ("Each machine can also have its own shortcut (Machines tab, Edit). A combination with Ctrl or Alt is less likely to clash with other apps.", "Cada máquina pode ter também o seu atalho (separador Máquinas, Editar). Uma combinação com Ctrl ou Alt tem menos probabilidade de chocar com outras aplicações."),
    ("Edit", "Editar"),
    ("Even as administrator, nothing can type on the secure desktop: UAC prompts, Ctrl+Alt+Del and the sign-in screen. Those need the laptop's own keyboard (or a hardware KVM). See Help.", "Mesmo como administrador, nada consegue escrever no ambiente seguro: avisos do UAC, Ctrl+Alt+Del e o ecrã de início de sessão. Para esses é preciso o teclado do próprio portátil (ou um KVM físico). Veja a Ajuda."),
    ("Files", "Ficheiros"),
    ("Fingerprint", "Impressão digital"),
    ("For each monitor, pick the input every machine is plugged into. Monitors switch in the order shown here, together with the keyboard and mouse.", "Em cada monitor, escolha a entrada a que cada máquina está ligada. Os monitores mudam pela ordem mostrada aqui, juntamente com o teclado e o rato."),
    ("Forget", "Esquecer"),
    ("Found on your network", "Encontradas na sua rede"),
    ("Help", "Ajuda"),
    ("Hotkey only", "Só atalho"),
    ("Inputs marked \"not listed\" are not in the monitor's capabilities string; some monitors accept them anyway.", "As entradas marcadas \"não listada\" não constam das capacidades do monitor; alguns monitores aceitam-nas mesmo assim."),
    ("Install", "Instalar"),
    ("Install DeskBridge", "Instalar o DeskBridge"),
    ("Install DeskBridge to find it in Start and Windows Search.", "Instale o DeskBridge para o encontrar no Iniciar e na Pesquisa do Windows."),
    ("Install update {0}", "Instalar a atualização {0}"),
    ("Install updates automatically", "Instalar atualizações automaticamente"),
    ("Install {0} and restart", "Instalar a {0} e reiniciar"),
    ("Installation", "Instalação"),
    ("Installed in {0}.", "Instalado em {0}."),
    ("Installing copies DeskBridge to your programs folder, adds it to the Start menu and Windows Search, and to Settings > Apps. No administrator rights are needed. Your settings are kept.", "Instalar copia o DeskBridge para a pasta de programas e adiciona-o ao menu Iniciar, à Pesquisa do Windows e a Definições > Aplicações. Não são precisos direitos de administrador. As suas definições mantêm-se."),
    ("Installing is only available on Windows.", "A instalação só está disponível no Windows."),
    ("It is in the Start menu and Windows Search, and in Settings > Apps.", "Está no menu Iniciar, na Pesquisa do Windows e em Definições > Aplicações."),
    ("Keyboard and mouse are plugged in here", "O teclado e o rato estão ligados aqui"),
    ("Language", "Idioma"),
    ("Last attempt failed: {0}", "A última tentativa falhou: {0}"),
    ("Layout", "Disposição"),
    ("Left", "Esquerda"),
    ("Link", "Ligação"),
    ("Lock its screen", "Bloquear o ecrã"),
    ("Log", "Registo"),
    ("MAC (for Wake)", "MAC (para Acordar)"),
    ("MAC (optional)", "MAC (opcional)"),
    ("Machines", "Máquinas"),
    ("Monitors", "Monitores"),
    ("Move down", "Descer"),
    ("Move up", "Subir"),
    ("Name", "Nome"),
    ("Name:", "Nome:"),
    ("No DDC/CI monitors found yet. Enable DDC/CI in each monitor's on-screen menu, then press Refresh.", "Ainda não foram encontrados monitores DDC/CI. Ative o DDC/CI no menu de cada monitor e carregue em Atualizar."),
    ("No other DeskBridge machines right now. Start DeskBridge on the other PC (same network) and allow it through Windows Firewall.", "Nenhuma outra máquina DeskBridge de momento. Abra o DeskBridge no outro PC (na mesma rede) e permita-o na Firewall do Windows."),
    ("No transfers yet.", "Ainda não há transferências."),
    ("No update available", "Sem atualizações"),
    ("None (hotkey only)", "Nenhum (só atalho)"),
    ("None yet. Add one found on the network below, or add it by hand.", "Ainda nenhuma. Adicione uma encontrada na rede abaixo, ou manualmente."),
    ("Not checked yet.", "Ainda não verificado."),
    ("Not connected", "Não ligado"),
    ("Not now", "Agora não"),
    ("Only available on Windows.", "Só disponível no Windows."),
    ("Open DeskBridge", "Abrir o DeskBridge"),
    ("Open log folder", "Abrir pasta do registo"),
    ("Open received files", "Abrir ficheiros recebidos"),
    ("Pick a connected machine to send files to first.", "Escolha primeiro uma máquina ligada para onde enviar os ficheiros."),
    ("Port", "Porta"),
    ("Port:", "Porta:"),
    ("Put windows back where they were when the monitors return", "Repor as janelas onde estavam quando os monitores voltam"),
    ("Quit", "Sair"),
    ("Read capabilities", "Ler capacidades"),
    ("Refresh", "Atualizar"),
    ("Release notes", "Notas da versão"),
    ("Remove", "Remover"),
    ("Remove DeskBridge from this PC? Your settings and pairing are kept.", "Remover o DeskBridge deste PC? As definições e o emparelhamento mantêm-se."),
    ("Restart", "Reiniciar"),
    ("Restart as administrator", "Reiniciar como administrador"),
    ("Right", "Direita"),
    ("Role", "Função"),
    ("Running from {0} (not installed).", "A correr a partir de {0} (não instalado)."),
    ("Same as Windows", "Igual ao Windows"),
    ("Saved monitors not detected right now", "Monitores guardados que não estão detetados agora"),
    ("Saved to {0} (attach it to bug reports)", "Guardado em {0} (anexe-o quando reportar problemas)"),
    ("Send a folder...", "Enviar uma pasta..."),
    ("Send files...", "Enviar ficheiros..."),
    ("Send to:", "Enviar para:"),
    ("Settings", "Definições"),
    ("Shortcut", "Atalho"),
    ("Show", "Mostrar"),
    ("Show its screens", "Mostrar os ecrãs dela"),
    ("Show this PC on all", "Mostrar este PC em todos"),
    ("Show this PC to other DeskBridge machines on the network", "Mostrar este PC às outras máquinas DeskBridge da rede"),
    ("Show {0} on all", "Mostrar {0} em todos"),
    ("Showing: {0}", "A mostrar: {0}"),
    ("Side", "Lado"),
    ("Start", "Iniciar"),
    ("Start the link when DeskBridge opens", "Iniciar a ligação quando o DeskBridge abre"),
    ("Start with Windows (hidden in the tray)", "Iniciar com o Windows (escondido na área de notificação)"),
    ("Start with Windows as administrator (no prompt at sign-in)", "Iniciar com o Windows como administrador (sem aviso ao iniciar sessão)"),
    ("Startup", "Arranque"),
    ("Stop", "Parar"),
    ("Stop the link to change these.", "Pare a ligação para alterar isto."),
    ("Stopped", "Parada"),
    ("Switch hotkey (cycles this PC and each connected machine):", "Atalho para mudar (alterna entre este PC e cada máquina ligada):"),
    ("Switch machines ({0})", "Mudar de máquina ({0})"),
    ("Switch monitor inputs", "Mudar as entradas dos monitores"),
    ("Switch with keyboard & mouse", "Mudar com o teclado e o rato"),
    ("Take keyboard and mouse back", "Recuperar o teclado e o rato"),
    ("Take the keyboard and mouse back before installing.", "Recupere o teclado e o rato antes de instalar."),
    ("That does not look like a full fingerprint.", "Isso não parece uma impressão digital completa."),
    ("The PC with the keyboard keeps the table of inputs and tells this machine which ones to select. Set them up on that PC.", "O PC com o teclado guarda a tabela de entradas e diz a esta máquina quais selecionar. Configure-as nesse PC."),
    ("This PC", "Este PC"),
    ("This machine", "Esta máquina"),
    ("This machine is on:", "Esta máquina está em:"),
    ("This machine is:", "Esta máquina é:"),
    ("Top", "Em cima"),
    ("Transfers", "Transferências"),
    ("Turn on \"Show this PC to other DeskBridge machines\" above to see them.", "Ative \"Mostrar este PC às outras máquinas DeskBridge\" acima para as ver."),
    ("Uninstall", "Desinstalar"),
    ("Uninstall DeskBridge...", "Desinstalar o DeskBridge..."),
    ("Unnamed machine", "Máquina sem nome"),
    ("Updates", "Atualizações"),
    ("Use keyboard and mouse here", "Usar o teclado e o rato aqui"),
    ("Version", "Versão"),
    ("Version {0} is available.", "A versão {0} está disponível."),
    ("Waiting for the PC on port {0}", "À espera do PC na porta {0}"),
    ("Wake", "Acordar"),
    ("What's new", "Novidades"),
    ("When switching", "Ao mudar"),
    ("Windows blocks typed keys and clicks from reaching windows that run as administrator (Task Manager, installers, admin terminals). Run DeskBridge as administrator on the machine being driven to control those too.", "O Windows impede que teclas e cliques cheguem a janelas que correm como administrador (Gestor de Tarefas, instaladores, terminais de administrador). Corra o DeskBridge como administrador na máquina controlada para as controlar também."),
    ("Windows did not return this monitor's model, so it cannot be configured. Make sure DDC/CI is on in its menu and that it is showing this machine, then press Refresh.", "O Windows não devolveu o modelo deste monitor, por isso não pode ser configurado. Confirme que o DDC/CI está ativo no menu e que está a mostrar esta máquina, e carregue em Atualizar."),
    ("You can also drop files on this window, or copy files and switch machines: they are pasted on the other side (Settings sets the size limit). Received files are saved in Downloads\\DeskBridge.", "Também pode largar ficheiros nesta janela, ou copiar ficheiros e mudar de máquina: são colados do outro lado (o limite de tamanho está nas Definições). Os ficheiros recebidos ficam em Transferências\\DeskBridge."),
    ("You have the latest version.", "Tem a versão mais recente."),
    ("Your machines", "As suas máquinas"),
    ("are sent automatically; bigger ones go through the Files tab.", "são enviados automaticamente; os maiores vão pelo separador Ficheiros."),
    ("can be driven", "pode ser controlada"),
    ("connected", "ligada"),
    ("copy it from the other PC's Machines tab", "copie-a do separador Máquinas do outro PC"),
    ("different version: update both", "versão diferente: atualize as duas"),
    ("done, {0}", "concluído, {0}"),
    ("driven by another PC", "controlada por outro PC"),
    ("driven by {0}", "controlado por {0}"),
    ("driving this PC", "a controlar este PC"),
    ("failed: {0}", "falhou: {0}"),
    ("fingerprint {0}", "impressão digital {0}"),
    ("for Wake-on-LAN", "para Wake-on-LAN"),
    ("from {0}", "de {0}"),
    ("has a keyboard", "tem teclado"),
    ("keyboard and mouse here", "teclado e rato aqui"),
    ("link off", "ligação desligada"),
    ("mouse off the {0} edge", "rato pela margem: {0}"),
    ("offline", "desligada"),
    ("on {0}", "em {0}"),
    ("online", "na rede"),
    ("seen at {0}", "vista em {0}"),
    ("the PC with the keyboard and mouse", "o PC com o teclado e o rato"),
    ("to {0}", "para {0}"),
    ("unknown, port {0}", "desconhecido, porta {0}"),
    ("waiting", "à espera"),
    ("whenever the link runs", "sempre que a ligação está ativa"),
    ("{0} (not listed)", "{0} (não listada)"),
    ("{0} connected", "{0} ligada(s)"),
    ("{0} is on:", "{0} está em:"),
    ("{0}, port {1}", "{0}, porta {1}"),
    ("{0}. Unidentified monitor", "{0}. Monitor não identificado"),
    ("How to use DeskBridge", "Como usar o DeskBridge"),
    ("Tabs", "Separadores"),
    ("Drag the tabs at the top of the window, or use the arrows here.", "Arraste os separadores no topo da janela, ou use as setas aqui."),
    ("Reset tab order", "Repor a ordem dos separadores"),
    ("Open on GitHub", "Abrir no GitHub"),
    ("Search:", "Pesquisar:"),
    ("e.g. firewall, monitor, files", "ex.: firewall, monitor, ficheiros"),
    ("Nothing in the guide matches that.", "Nada no guia corresponde a isso."),
    ("Still stuck? The Log tab shows what DeskBridge did and any errors. Issues: github.com/thomastabs/deskbridge/issues", "Ainda com problemas? O separador Registo mostra o que o DeskBridge fez e os erros. Problemas: github.com/thomastabs/deskbridge/issues"),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// Every `tr("...")`/`trf("...")` in the UI has a Portuguese entry.
    #[test]
    fn all_ui_text_is_translated() {
        let sources = [
            include_str!("app.rs"),
            include_str!("app/machines.rs"),
            include_str!("app/help.rs"),
            include_str!("app/layout.rs"),
            include_str!("app/files.rs"),
            include_str!("app/settings.rs"),
        ];
        let mut missing = Vec::new();
        for src in sources {
            for pat in ["tr(", "trf("] {
                let mut rest = src;
                while let Some(i) = rest.find(pat) {
                    // Skip identifiers that merely end in "tr(", e.g. "str(".
                    let before = rest[..i].chars().last();
                    rest = &rest[i + pat.len()..];
                    if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                        continue;
                    }
                    let trimmed = rest.trim_start();
                    let Some(body) = trimmed.strip_prefix('"') else {
                        continue;
                    };
                    rest = body;
                    let end = find_end(rest);
                    let key = unescape(&rest[..end]);
                    if !table().contains_key(key.as_str()) {
                        missing.push(key);
                    }
                    rest = &rest[end..];
                }
            }
        }
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "untranslated: {missing:#?}");
    }

    /// End of a Rust string literal body (handles `\"` and `\` line breaks).
    fn find_end(s: &str) -> usize {
        let b = s.as_bytes();
        let mut i = 0;
        while i < b.len() {
            match b[i] {
                b'\\' => i += 2,
                b'"' => return i,
                _ => i += 1,
            }
        }
        b.len()
    }

    fn unescape(s: &str) -> String {
        let mut out = String::new();
        let mut chars = s.chars().peekable();
        while let Some(c) = chars.next() {
            if c != '\\' {
                out.push(c);
                continue;
            }
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                // Line continuation (LF, or CRLF in a Windows checkout).
                Some('\n') | Some('\r') => {
                    while chars.peek().is_some_and(|c| c.is_whitespace()) {
                        chars.next();
                    }
                }
                Some(o) => {
                    out.push('\\');
                    out.push(o);
                }
                None => {}
            }
        }
        out
    }

    #[test]
    fn substitution() {
        PORTUGUESE.store(false, Ordering::Relaxed);
        assert_eq!(trf("{0} of {1}", &[&1, &"x"]), "1 of x");
    }
}
