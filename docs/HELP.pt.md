# Ajuda do DeskBridge

O DeskBridge permite usar um teclado, um rato e um conjunto de monitores com
vários computadores. Carregue numa tecla, ou leve o rato para fora de uma
margem do ecrã, e o teclado, o rato e as entradas dos monitores passam para
outra máquina. Este guia também está na aplicação (separador Ajuda).

## Início rápido

Da primeira vez que o DeskBridge abre, um assistente guia estes passos.

1. Abra o DeskBridge em todos os computadores. Carregue em **Instalar** na
   barra no topo para que apareça no menu Iniciar e na Pesquisa do Windows.
2. No menu de cada monitor, ative o **DDC/CI**.
3. Separador **Definições**: no computador com o teclado e o rato ligados,
   escolha **o PC com o teclado e o rato**. Nos outros, escolha **controlado
   por outro PC**.
4. Separador **Máquinas**, em todos os computadores: os outros aparecem em
   **Encontradas na sua rede**. Confirme a impressão digital e carregue em
   **Adicionar**. Permita o DeskBridge na Firewall do Windows quando pedido.
5. Separador **Monitores**, no PC com o teclado: em cada monitor, escolha a
   entrada deste PC e a entrada de cada máquina (**Não ligado** para as que
   não estão ligadas a esse monitor).
6. Carregue em **Scroll Lock** para mudar. Carregue outra vez para passar à
   máquina seguinte, e de volta a este PC depois da última.

## Mudar de computador

- **O atalho** (Scroll Lock, a não ser que o mude nas Definições) alterna:
  este PC, cada máquina ligada, e volta. Funciona sempre, mesmo que uma
  máquina deixe de responder.
- **Um atalho por máquina**: separador Máquinas, **Editar**, **Atalho**, por
  exemplo Ctrl+Alt+1. Vai diretamente para essa máquina; outra vez, volta.
- **Margens do ecrã**: arraste uma máquina para um lado na caixa
  **Disposição**. Levar o rato para fora dessa margem muda para ela; na
  máquina, a margem oposta volta. As máquinas em **Só atalho** não têm margem.
- **Botões**: **Usar o teclado e o rato aqui** numa máquina, ou **Mudar de
  máquina** no menu do ícone.
- **Área de transferência**: o texto copiado vai consigo em cada mudança. Os
  ficheiros são enviados no separador Ficheiros (abaixo).
- Se uma ligação cair, o teclado e o rato voltam a este PC, as teclas premidas
  na outra máquina são libertadas e os monitores voltam.

## Extras úteis

- **Nome no ecrã**: quando o teclado chega a uma máquina, o nome dela aparece
  no meio do ecrã durante um segundo (Definições, Ao mudar).
- **Voltar**: nas Definições pode definir um atalho (por exemplo
  Ctrl+Alt+Retrocesso) que volta à máquina usada antes. O menu do ícone também
  o tem.
- **Menu do ícone**: **Teclado e rato para** e **Bloquear o ecrã de** mostram
  todas as máquinas; **Monitores que acompanham** muda de cenário; **Enviar uma
  captura de ecrã** envia uma imagem de todos os ecrãs.
- **Acordar com o atalho**: o atalho de uma máquina envia Wake-on-LAN quando
  ela está desligada, se o MAC estiver preenchido.
- **Jogos**: enquanto uma aplicação em ecrã inteiro está à frente, as margens
  do ecrã não fazem nada, para o rato não fugir para outra máquina a meio do
  jogo. Os atalhos continuam a funcionar.
- **Mudanças recentes** (separador Máquinas) mostra para onde foi o teclado e
  quando; **Tempo em cada máquina** mostra os totais de hoje e dos últimos 7
  dias.
- **Janela mini**: o botão **Mini** (em cima, à direita) transforma a janela
  numa barra pequena sempre à frente, com um botão por máquina e Voltar.
- **Pré-visualizar** (separador Máquinas) mostra o ecrã de uma máquina ligada
  numa janela pequena, cerca de uma vez por segundo, sem mudar.
- **Velocidade do rato** por máquina (Máquinas, Editar), quando o cursor de
  uma máquina parece mais lento.
- **Som**: nas Definições pode silenciar cada computador enquanto o teclado
  está noutro, e voltar a ligar o som quando regressa.
- **Escurecer**: nas Definições pode escurecer os monitores que ficam neste
  PC enquanto trabalha noutra máquina.
- **Comando no telemóvel**: Definições, Comando no telemóvel: leia o código QR
  para mudar de máquina, de cenário, bloquear, acordar e aplicar Dia/Noite a
  partir do telemóvel.

## Separador Monitores

- Cada monitor detetado tem um cartão. **A mostrar** é a entrada atual.
- **Esta máquina está em** e **<máquina> está em**: as entradas a que cada
  computador está ligado. **Mostrar** testa uma. As entradas "(não listada)"
  não constam da lista do monitor, mas alguns aceitam-nas mesmo assim.
- **Mudar com o teclado e o rato**: desmarque os monitores que devem ficar.
- **Nome** e **Subir / Descer**: dê nomes aos monitores e defina a ordem.
- **Mostrar este PC em todos** / **Mostrar <máquina> em todos**: muda só os
  monitores, não o teclado.
- **Monitores que acompanham**: guarde cenários como "Os dois ecrãs" ou "Só o
  AOC" (marque os monitores, escreva um nome, **Guardar como cenário**) e
  escolha um aqui ou no menu do ícone.
- **Brilho** e **Contraste**, quando o monitor os indica. **Guardar como Dia**
  / **Guardar como Noite** guardam os valores atuais; os botões **Dia** e
  **Noite** no topo aplicam-nos a todos os monitores.
- **Testar entradas** experimenta cada entrada durante alguns segundos, diz
  quais mostram imagem e volta. Se uma mostrar outro computador, este PC pode
  perder o monitor até ser mudado de volta a partir de lá.
- Depois de mudar, o DeskBridge verifica cada monitor e repete nos que não
  mudaram (Definições, **Verificar os monitores depois de mudar**).
- **Monitores guardados que não estão detetados agora**: um monitor a mostrar
  outro computador desaparece do Windows. **Esquecer** remove os que já não usa.
- O PC com o teclado guarda esta tabela e diz à máquina que está no ecrã que
  entradas selecionar (um monitor normalmente só obedece ao computador que
  está a mostrar).

## Janelas no sítio

Quando um monitor muda para outra máquina, o Windows pensa que foi desligado e
move as janelas para os outros ecrãs. Com **Repor as janelas onde estavam**
ativo (Definições), o DeskBridge memoriza a posição de cada janela antes de os
monitores saírem e repõe-nas quando voltam. As janelas que correm como
administrador só são repostas se o DeskBridge também correr como administrador.

## Ficheiros

- Separador **Ficheiros**: **Enviar ficheiros...** ou **Enviar uma pasta...**,
  ou largue ficheiros na janela do DeskBridge. Escolha a máquina em **Enviar
  para**.
- O separador **Ficheiros** mostra **(1)**, **(2)**... quando chegam ficheiros,
  e aparece um aviso no canto: clique nele para abrir o ficheiro.
- **Enviar uma captura de ecrã** captura todos os ecrãs desta máquina e envia.
- **Explorador**: clique direito em ficheiros, **Enviar para**, **DeskBridge -
  <máquina>** (Definições, Ficheiros, liga ou desliga estas entradas).
- Os ficheiros recebidos ficam em **Transferências\DeskBridge** (a pasta
  Downloads). **Abrir ficheiros recebidos** abre essa pasta. Ficheiros com o
  mesmo nome recebem "(2)", "(3)"...
- As transferências mostram o progresso e podem ser canceladas. Usam a mesma
  ligação cifrada.

## Separador Máquinas

- **Este PC**: nome, função, endereço, versão e impressão digital.
- **Código de emparelhamento**: junto a cada máquina, um código de seis
  dígitos. Os dois PCs mostram o mesmo código um para o outro; confirme antes
  de adicionar.
- **As suas máquinas**: ponto verde = ligada, azul = na rede (DeskBridge
  aberto), cinzento = desligada. Aparece um aviso se a versão for diferente.
- **Editar**: endereço, porta, MAC, impressão digital, **Ligar sempre que a
  ligação está ativa**, o **Lado** e o **Atalho**.
- **Bloquear o ecrã** bloqueia-a, como Win+L. **Acordar** envia um pacote
  Wake-on-LAN (preencha o MAC; normalmente só por cabo).
- **Disposição**: arraste as máquinas à volta de **Este PC** para definir que
  margem leva a onde.
- **Adicionar uma máquina manualmente**: para computadores que a descoberta
  não vê (outra sub-rede).

## Separador Definições

- **Ligação**: o estado de cada ligação, **Iniciar**, **Parar** e **Reiniciar**.
- **Esta máquina**: função, nome, porta e o atalho para mudar.
- **Ao mudar**: monitores, posição das janelas e texto da área de
  transferência.
- **Arranque**: iniciar a ligação ao abrir; iniciar com o Windows.
- **Modo de administrador**: ver abaixo.
- **Idioma**: inglês ou português, ou igual ao Windows.
- **Verificação**: **Verificar tudo** analisa as ligações, os monitores, o
  atalho e as versões, e oferece uma correção ao lado de cada problema (por
  exemplo **Permitir na firewall**). **Configurar de novo** reabre o
  assistente de configuração.
- **Reportar problemas**: **Abrir pasta do registo** mostra o `deskbridge.log`;
  **Copiar diagnóstico** copia versões, definições (sem impressões digitais nem
  endereços) e as últimas 200 linhas do registo.
- **Cópia de segurança**: **Exportar definições...** e **Importar
  definições...** levam máquinas, monitores e opções para um PC novo. A
  identidade do PC não é incluída.

## Janelas de administrador, UAC e ecrã de bloqueio

- O Windows não deixa programas normais escrever em janelas que correm como
  administrador (Gestor de Tarefas, instaladores, terminais de administrador).
  **Reiniciar como administrador** (Definições) na máquina controlada resolve
  isso. **Iniciar com o Windows como administrador** fá-lo em cada início de
  sessão, sem aviso.
- Os avisos do UAC, o Ctrl+Alt+Del e os ecrãs de início de sessão e de
  bloqueio são um ambiente seguro à parte. Nenhum programa da sua sessão
  consegue escrever lá, nem como administrador. Para isso seria preciso um
  serviço a correr como SYSTEM, que o DeskBridge não instala: num portátil de
  trabalho, isso teria de ser aprovado pela equipa de IT. Use o teclado desse
  computador nesses casos, ou **Bloquear o ecrã** e desbloqueie com o teclado
  dele ou o Windows Hello.

## Ícone na área de notificação

- O ponto mostra o estado: cinzento = ligação desligada, amarelo = à espera,
  verde = ligado, azul = teclado e rato noutra máquina.
- Clique esquerdo abre a janela. Clique direito para **Abrir**, **Mudar de
  máquina**, **Instalar a atualização** e **Sair**.
- Fechar a janela só a esconde. Use **Sair** no menu do ícone para fechar.

## Atualizações e instalação

- O separador **Atualizações** procura novas versões no GitHub ao iniciar e a
  cada seis horas. **Instalar e reiniciar** atualiza no sítio. As
  transferências são verificadas com o checksum SHA-256 da versão.
- **Instalar atualizações automaticamente** nunca reinicia enquanto o teclado
  e o rato estão noutra máquina.
- Atualize todos os computadores: versões diferentes podem recusar ligar.
- **Instalação** põe o DeskBridge no menu Iniciar, na Pesquisa do Windows e em
  Definições > Aplicações. Desinstalar mantém as definições.

## Resolução de problemas

- **Comece por Definições, Verificar tudo**: indica a causa provável e
  oferece uma correção. No separador Registo, os erros conhecidos têm uma
  explicação por baixo.

- **Nenhum monitor listado**: ative o DDC/CI no menu do monitor e carregue em
  Atualizar. Algumas docks e adaptadores bloqueiam o DDC.
- **"O Windows já não vê este monitor"**: está a mostrar outro computador.
  Mude a partir desse (com o DeskBridge aberto) ou com o botão do monitor.
- **Um monitor volta logo atrás**: não há sinal nessa entrada. Teste com o
  outro computador ligado e acordado.
- **Fica em "A ligar"**: confirme que o outro computador está ligado, que o
  endereço está certo e que a Firewall do Windows permite o DeskBridge (TCP
  45454, UDP 45455).
- **"does not match the paired fingerprint"**: volte a adicionar a máquina dos
  dois lados.
- **O atalho não faz nada**: outra aplicação pode usar as mesmas teclas.
  Escolha outra combinação nas Definições.
- **Aviso do SmartScreen**: a aplicação não tem assinatura digital. Escolha
  "Mais informações" e depois "Executar mesmo assim", se confiar na versão.
- **Computadores de trabalho**: fale com a equipa de IT antes de instalar.
  Ferramentas que capturam e injetam teclado e rato podem ser assinaladas pelo
  software de segurança.
- **Reportar um problema**: Definições, **Copiar diagnóstico**, e cole no
  pedido (ou anexe o `deskbridge.log`).
- **Histórico da área de transferência** (separador Ficheiros): os últimos
  textos copiados em qualquer máquina, só em memória. As palavras-passe de
  gestores de palavras-passe ficam de fora.

## Segurança

- As ligações são cifradas (TLS 1.3) e cada computador só aceita os
  computadores que adicionou, identificados pela impressão digital.
- A descoberta na rede só partilha nome, versão, função e impressão digital, e
  nunca é confiada por si só. Desligue-a em redes em que não confia.
- Os ficheiros recebidos só vão para Transferências\DeskBridge; nomes que
  tentem chegar a outras pastas são limpos.
- As definições, a identidade e o registo estão em `%APPDATA%\DeskBridge`.
