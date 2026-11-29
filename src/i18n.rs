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
    ("Automatic installs wait while the keyboard and mouse are on another machine. Updates are downloaded from this project's GitHub releases and checked against the release's SHA-256 checksum before they replace the app.", "As instalações automáticas esperam enquanto o teclado e o rato estão noutra máquina. As atualizações são descarregadas das versões do projeto no GitHub e verificadas com o checksum SHA-256 antes de substituírem a aplicação."),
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
    ("Copy", "Copiar"),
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
    ("You have the latest version.", "Tem a versão mais recente."),
    ("Your machines", "As suas máquinas"),
    ("can be driven", "pode ser controlada"),
    ("connected", "ligada"),
    ("copy it from the other PC's Machines tab", "copie-a do separador Máquinas do outro PC"),
    ("different version: update both", "versão diferente: atualize as duas"),
    ("done, {0}", "concluído, {0}"),
    ("driven by another PC", "controlada por outro PC"),
    ("driven by {0}", "controlado por {0}"),
    ("driving this PC", "a controlar este PC"),
    ("failed: {0}", "falhou: {0}"),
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
    ("A computer that is not in your machines list tried to connect. If it is yours, add it in the Machines tab.", "Um computador que não está na sua lista de máquinas tentou ligar-se. Se for seu, adicione-o no separador Máquinas."),
    ("A few steps: say what this computer is, pair it with the other one, tell DeskBridge which monitor inputs to use, and try the hotkey. Do the same on the other computer.", "Alguns passos: diga o que é este computador, emparelhe-o com o outro, indique ao DeskBridge que entradas dos monitores usar e experimente o atalho. Faça o mesmo no outro computador."),
    ("A monitor did not report its model, so it cannot be set up.", "Um monitor não indicou o modelo, por isso não pode ser configurado."),
    ("A small bar that stays on top", "Uma barra pequena sempre à frente"),
    ("About one picture a second, only while this window is open.", "Cerca de uma imagem por segundo, só enquanto esta janela está aberta."),
    ("Add at least one machine to continue (or Skip).", "Adicione pelo menos uma máquina para continuar (ou Saltar)."),
    ("All set", "Tudo pronto"),
    ("Allow through the firewall", "Permitir na firewall"),
    ("Anyone with this address on your network can switch your machines: keep it to yourself, and make a new one if it leaks. Allow DeskBridge through the firewall if the phone cannot open it.", "Qualquer pessoa na sua rede com este endereço pode mudar as suas máquinas: guarde-o para si e crie um novo se for divulgado. Permita o DeskBridge na firewall se o telemóvel não o conseguir abrir."),
    ("Back", "Voltar"),
    ("Check again", "Verificar outra vez"),
    ("Check everything", "Verificar tudo"),
    ("Clipboard history", "Histórico da área de transferência"),
    ("Connected to the PC.", "Ligado ao PC."),
    ("Control DeskBridge from a phone on the same network", "Controlar o DeskBridge a partir de um telemóvel na mesma rede"),
    ("DeskBridge is not running as administrator here, so it cannot type into administrator windows (Task Manager, installers).", "O DeskBridge não está a correr como administrador aqui, por isso não consegue escrever em janelas de administrador (Gestor de Tarefas, instaladores)."),
    ("DeskBridge {0} is available.", "O DeskBridge {0} está disponível."),
    ("Dim monitors that stay on this PC while I'm on another machine, to", "Escurecer os monitores que ficam neste PC enquanto estou noutra máquina, para"),
    ("Everything looks good.", "Está tudo bem."),
    ("Finish", "Concluir"),
    ("For each monitor, pick the input this PC uses and the input the other computer is plugged into. Show tries one; Test inputs finds them for you.", "Em cada monitor, escolha a entrada que este PC usa e a entrada a que o outro computador está ligado. Mostrar experimenta uma; Testar entradas descobre-as por si."),
    ("Full window", "Janela completa"),
    ("Health check", "Verificação"),
    ("Here is what DeskBridge checked:", "Isto é o que o DeskBridge verificou:"),
    ("Hotkey ready: {0}.", "Atalho pronto: {0}."),
    ("It works: there and back.", "Funciona: ida e volta."),
    ("Last 7 days", "Últimos 7 dias"),
    ("Looks at the connections, monitors, hotkey and versions.", "Verifica as ligações, os monitores, o atalho e as versões."),
    ("Mini", "Mini"),
    ("Monitor inputs", "Entradas dos monitores"),
    ("Mouse speed", "Velocidade do rato"),
    ("Mute this computer's sound while the keyboard is elsewhere", "Silenciar o som deste computador enquanto o teclado está noutro"),
    ("New address", "Novo endereço"),
    ("Next", "Seguinte"),
    ("No machines added yet: add the other computer in the Machines tab (on both computers).", "Ainda não há máquinas: adicione o outro computador no separador Máquinas (nos dois computadores)."),
    ("No monitors answer DDC/CI. Turn on DDC/CI in each monitor's menu; some docks and adapters block it.", "Nenhum monitor responde por DDC/CI. Ative o DDC/CI no menu de cada monitor; algumas docks e adaptadores bloqueiam-no."),
    ("Nothing copied yet.", "Ainda nada copiado."),
    ("Nothing is listening on the other computer: DeskBridge is not running there, its link is stopped, or Windows Firewall blocks it.", "Nada está à escuta no outro computador: o DeskBridge não está a correr lá, a ligação está parada, ou a Firewall do Windows bloqueia-o."),
    ("Nothing to do here: the PC with the keyboard keeps the monitor inputs and tells this computer what to switch.", "Nada a fazer aqui: o PC com o teclado guarda as entradas dos monitores e diz a este computador o que mudar."),
    ("Nothing yet.", "Ainda nada."),
    ("Now press {0}: the keyboard, mouse and monitors go to the other computer. Press it again to come back.", "Agora carregue em {0}: o teclado, o rato e os monitores passam para o outro computador. Carregue outra vez para voltar."),
    ("Open DeskBridge on the other computer too. It appears below with a code; check the other computer shows the same code, then press Add. Do the same over there.", "Abra também o DeskBridge no outro computador. Aparece abaixo com um código; confirme que o outro computador mostra o mesmo código e carregue em Adicionar. Faça o mesmo lá."),
    ("Open Machines", "Abrir Máquinas"),
    ("Open Monitors", "Abrir Monitores"),
    ("Open hidden in the tray (the window opens from the tray icon)", "Abrir escondido na área de notificação (a janela abre pelo ícone)"),
    ("Pair the computers", "Emparelhar os computadores"),
    ("Phone remote", "Comando no telemóvel"),
    ("Pick the key that moves the keyboard and mouse between computers:", "Escolha a tecla que passa o teclado e o rato entre computadores:"),
    ("Preview", "Pré-visualizar"),
    ("Restart the link", "Reiniciar a ligação"),
    ("Run setup again", "Configurar de novo"),
    ("Scan with the phone's camera, or open:", "Leia com a câmara do telemóvel, ou abra:"),
    ("Search", "Pesquisar"),
    ("See its screen in a small window", "Ver o ecrã dela numa janela pequena"),
    ("Set up DeskBridge", "Configurar o DeskBridge"),
    ("Skip setup", "Saltar configuração"),
    ("The computers run different DeskBridge versions. Update both.", "Os computadores têm versões diferentes do DeskBridge. Atualize os dois."),
    ("The hotkey {0} is a plain letter or number, so it switches while you type. Add Ctrl or Alt.", "O atalho {0} é uma letra ou número simples, por isso muda enquanto escreve. Junte Ctrl ou Alt."),
    ("The keyboard and mouse hook could not start. Restart DeskBridge; security software can block it.", "A captura do teclado e do rato não arrancou. Reinicie o DeskBridge; o software de segurança pode bloqueá-la."),
    ("The keyboard hook could not start. Restart DeskBridge; security software can block it.", "A captura do teclado não arrancou. Reinicie o DeskBridge; o software de segurança pode bloqueá-la."),
    ("The last texts copied on any machine, newest first. Kept in memory only; passwords copied from password managers are left out.", "Os últimos textos copiados em qualquer máquina, os mais recentes primeiro. Só ficam em memória; as palavras-passe copiadas de gestores de palavras-passe ficam de fora."),
    ("The link is not running: start it in Settings.", "A ligação não está ativa: inicie-a nas Definições."),
    ("The link is waiting for the PC. Press the hotkey on the PC to try it.", "A ligação está à espera do PC. Carregue no atalho no PC para experimentar."),
    ("The monitor did not accept the command. Turn on DDC/CI in its menu; some docks, hubs and adapters block it.", "O monitor não aceitou o comando. Ative o DDC/CI no menu dele; algumas docks, hubs e adaptadores bloqueiam-no."),
    ("The monitor is showing another computer, so this one cannot reach it. Switch from there, or press the monitor's input button.", "O monitor está a mostrar outro computador, por isso este não lhe chega. Mude a partir de lá, ou use o botão de entrada do monitor."),
    ("The old address stops working.", "O endereço antigo deixa de funcionar."),
    ("The other computer did not answer: it is off or asleep, on another network, the address changed, or its firewall drops the connection.", "O outro computador não respondeu: está desligado ou a dormir, noutra rede, o endereço mudou, ou a firewall dele corta a ligação."),
    ("The two computers do not recognise each other (one was reinstalled, or it was added on one side only). Remove it and add it again on both computers.", "Os dois computadores não se reconhecem (um foi reinstalado, ou foi adicionado só de um lado). Remova-o e adicione-o outra vez nos dois computadores."),
    ("This PC's identity (its encryption key) could not be loaded. Check that %APPDATA%\\DeskBridge can be written.", "Não foi possível carregar a identidade deste PC (a chave de cifra). Confirme que é possível escrever em %APPDATA%\\DeskBridge."),
    ("This PC's network address is unknown.", "O endereço de rede deste PC é desconhecido."),
    ("This computer is:", "Este computador é:"),
    ("Time on each machine", "Tempo em cada máquina"),
    ("Today", "Hoje"),
    ("Try the hotkey", "Experimentar o atalho"),
    ("Update", "Atualizar"),
    ("Waiting for the first picture...", "À espera da primeira imagem..."),
    ("Waiting for the other computer to connect...", "À espera que o outro computador se ligue..."),
    ("Welcome", "Boas-vindas"),
    ("Windows refused: this needs administrator rights.", "O Windows recusou: é preciso ser administrador."),
    ("You can run setup again from Settings.", "Pode configurar de novo nas Definições."),
    ("{0} (live)", "{0} (em direto)"),
    ("{0} does not answer when asked for its input (DDC/CI may be off).", "{0} não responde quando se pergunta a entrada (o DDC/CI pode estar desligado)."),
    ("{0} error(s) in the log recently: the Log tab explains each one.", "{0} erro(s) recentes no registo: o separador Registo explica cada um."),
    ("{0} has no fingerprint: remove it and add it again.", "{0} não tem impressão digital: remova-a e adicione-a outra vez."),
    ("{0} has no inputs set yet.", "{0} ainda não tem entradas definidas."),
    ("{0} is connected.", "{0} está ligada."),
    ("{0} is not reachable: is it on, awake, on the same network, with DeskBridge running?", "{0} não responde: está ligada, acordada, na mesma rede e com o DeskBridge aberto?"),
    ("{0} is not set to switch to any machine.", "{0} não está configurado para mudar para nenhuma máquina."),
    ("{0} is on the network but not connecting. Windows Firewall is the usual cause; also check it lists this PC in its Machines tab.", "{0} está na rede mas não se liga. A causa habitual é a Firewall do Windows; confirme também que tem este PC no separador Máquinas."),
    ("{0} runs DeskBridge {1}, this PC runs {2}: update both to the same version.", "{0} tem o DeskBridge {1} e este PC tem o {2}: atualize os dois para a mesma versão."),
    ("{0} switches for {1}.", "{0} muda para {1}."),
    ("{0}: {1} is set to the same input as this PC, so switching does nothing.", "{0}: {1} está na mesma entrada que este PC, por isso mudar não faz nada."),
    ("A machine's shortcut wakes it when it is off (needs its MAC)", "O atalho de uma máquina acorda-a quando está desligada (precisa do MAC)"),
    ("Add the machines to Explorer's right-click \"Send to\" menu", "Adicionar as máquinas ao menu \"Enviar para\" do Explorador (clique direito)"),
    ("Attach deskbridge.log, or paste the diagnostics, when reporting a problem. Diagnostics leave out fingerprints and addresses.", "Anexe o deskbridge.log, ou cole o diagnóstico, quando reportar um problema. O diagnóstico não inclui impressões digitais nem endereços."),
    ("Back to the previous machine", "Voltar à máquina anterior"),
    ("Back to the previous machine:", "Voltar à máquina anterior:"),
    ("Backup", "Cópia de segurança"),
    ("Before adding, check that the other PC shows the same code next to this PC's name. Add each PC on the other one too.", "Antes de adicionar, confirme que o outro PC mostra o mesmo código junto ao nome deste PC. Adicione cada PC no outro também."),
    ("Brightness", "Brilho"),
    ("Captures all of this machine's screens and sends the picture.", "Captura todos os ecrãs desta máquina e envia a imagem."),
    ("Check the monitors after switching and retry any that missed it", "Verificar os monitores depois de mudar e repetir nos que falharam"),
    ("Contrast", "Contraste"),
    ("Copy diagnostics", "Copiar diagnóstico"),
    ("Day", "Dia"),
    ("Day {0}, Night {1} (brightness/contrast)", "Dia {0}, Noite {1} (brilho/contraste)"),
    ("Delete scene", "Apagar cenário"),
    ("Each monitor's own setting", "A opção de cada monitor"),
    ("Export settings...", "Exportar definições..."),
    ("Exports machines, monitors and options to a file. This PC's identity is not included: after importing on a new PC, add it again on the other machines.", "Exporta máquinas, monitores e opções para um ficheiro. A identidade deste PC não é incluída: depois de importar num PC novo, adicione-o outra vez nas outras máquinas."),
    ("Import settings...", "Importar definições..."),
    ("Keyboard and mouse to", "Teclado e rato para"),
    ("Lock the screen of", "Bloquear o ecrã de"),
    ("Monitors that follow", "Monitores que acompanham"),
    ("Monitors that follow:", "Monitores que acompanham:"),
    ("Night", "Noite"),
    ("Pause screen edges while a full-screen app or game is in front", "Pausar as margens do ecrã enquanto uma aplicação ou jogo em ecrã inteiro está à frente"),
    ("Recent switches", "Mudanças recentes"),
    ("Save as Day", "Guardar como Dia"),
    ("Save as Night", "Guardar como Noite"),
    ("Save as scene", "Guardar como cenário"),
    ("Saves the monitors ticked now under this name.", "Guarda os monitores marcados agora com este nome."),
    ("Send a screenshot", "Enviar uma captura de ecrã"),
    ("Show a notice when files arrive", "Mostrar um aviso quando chegam ficheiros"),
    ("Show the machine's name on screen when the keyboard arrives", "Mostrar o nome da máquina no ecrã quando o teclado chega"),
    ("Test inputs", "Testar entradas"),
    ("Tries every input for a few seconds and comes back. If an input shows another computer, this PC may lose the monitor until you switch it back from there or with the monitor's button.", "Experimenta cada entrada durante alguns segundos e volta. Se uma entrada mostrar outro computador, este PC pode perder o monitor até o mudar de volta a partir desse computador ou com o botão do monitor."),
    ("Waking {0}...", "A acordar {0}..."),
    ("code {0}", "código {0}"),
    ("e.g. AOC only", "ex.: Só o AOC"),
    ("{0} sent {1} items. Click to open.", "{0} enviou {1} itens. Clique para abrir."),
    ("{0} sent {1}. Click to open.", "{0} enviou {1}. Clique para abrir."),
    ("Copy clipboard text", "Copiar o texto da área de transferência"),
    ("Files are sent from the Files tab, or by dropping them on this window.", "Os ficheiros são enviados no separador Ficheiros, ou largando-os nesta janela."),
    ("You can also drop files on this window. Received files are saved in Downloads\\DeskBridge. Only text is copied with the clipboard.", "Também pode largar ficheiros nesta janela. Os ficheiros recebidos ficam em Transferências\\DeskBridge. A área de transferência só copia texto."),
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
            include_str!("core.rs"),
            include_str!("health.rs"),
            include_str!("app/extras.rs"),
            include_str!("app/wizard.rs"),
        ];
        let mut missing = Vec::new();
        let mut used = std::collections::HashSet::new();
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
                        missing.push(key.clone());
                    }
                    used.insert(key);
                    rest = &rest[end..];
                }
            }
        }
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "untranslated: {missing:#?}");
        let mut stale: Vec<&str> = PT
            .iter()
            .map(|(en, _)| *en)
            .filter(|en| !used.contains(*en))
            .collect();
        stale.sort();
        assert!(stale.is_empty(), "translations no longer used: {stale:#?}");
        assert_eq!(PT.len(), table().len(), "duplicate English keys");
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
