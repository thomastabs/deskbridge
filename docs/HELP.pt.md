# Ajuda do DeskBridge

O DeskBridge permite usar um teclado, um rato e um conjunto de monitores com
vários computadores. Carregue numa tecla, ou leve o rato para fora de uma
margem do ecrã, e o teclado, o rato e as entradas dos monitores passam para
outra máquina. Este guia também está na aplicação (separador Ajuda).

## Início rápido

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
- **Área de transferência**: o texto copiado, e os ficheiros copiados até ao
  limite das Definições, vão consigo em cada mudança.
- Se uma ligação cair, o teclado e o rato voltam a este PC, as teclas premidas
  na outra máquina são libertadas e os monitores voltam.

## Separador Monitores

- Cada monitor detetado tem um cartão. **A mostrar** é a entrada atual.
- **Esta máquina está em** e **<máquina> está em**: as entradas a que cada
  computador está ligado. **Mostrar** testa uma. As entradas "(não listada)"
  não constam da lista do monitor, mas alguns aceitam-nas mesmo assim.
- **Mudar com o teclado e o rato**: desmarque os monitores que devem ficar.
- **Nome** e **Subir / Descer**: dê nomes aos monitores e defina a ordem.
- **Mostrar este PC em todos** / **Mostrar <máquina> em todos**: muda só os
  monitores, não o teclado.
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
- **Copiar e mudar**: copie ficheiros no Explorador, mude de máquina e cole. Os
  ficheiros até ao limite das Definições (512 MB por omissão) vão sozinhos.
- Os ficheiros recebidos ficam em **Transferências\DeskBridge** (a pasta
  Downloads). **Abrir ficheiros recebidos** abre essa pasta. Ficheiros com o
  mesmo nome recebem "(2)", "(3)"...
- As transferências mostram o progresso e podem ser canceladas. Usam a mesma
  ligação cifrada.

## Separador Máquinas

- **Este PC**: nome, função, endereço, versão e impressão digital.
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
- **Ao mudar**: monitores, posição das janelas, área de transferência e o
  limite para ficheiros copiados.
- **Arranque**: iniciar a ligação ao abrir; iniciar com o Windows.
- **Modo de administrador**: ver abaixo.
- **Idioma**: inglês ou português, ou igual ao Windows.
- **Separadores**: arraste os separadores no topo da janela para os reordenar,
  ou use Subir / Descer aqui. **Repor a ordem dos separadores** volta ao
  original. O DeskBridge abre no primeiro separador.
- **Reportar problemas**: **Abrir pasta do registo** mostra o `deskbridge.log`.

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
- **Reportar um problema**: separador Registo, **Abrir pasta do registo**,
  anexe o `deskbridge.log`.

## Segurança

- As ligações são cifradas (TLS 1.3) e cada computador só aceita os
  computadores que adicionou, identificados pela impressão digital.
- A descoberta na rede só partilha nome, versão, função e impressão digital, e
  nunca é confiada por si só. Desligue-a em redes em que não confia.
- Os ficheiros recebidos só vão para Transferências\DeskBridge; nomes que
  tentem chegar a outras pastas são limpos.
- As definições, a identidade e o registo estão em `%APPDATA%\DeskBridge`.
