// SPDX-License-Identifier: CC-BY-4.0
import type { GuidesCopy } from '../../guides';

const pt: GuidesCopy = {
  kicker: 'Guias',
  title: 'Guias passo a passo.',
  steps: 'Passos',
  faq: 'Perguntas',
  more: 'Mais guias',
  download: 'Baixar o Vitral',
  home: 'Vitral',
  windows: {
    nav: 'Segundo monitor no Windows',
    title: 'Tablet como segundo monitor no Windows 10 e 11 — Vitral',
    description:
      'Como usar tablet, celular ou iPad como segundo monitor no Windows 10 e 11, por Wi-Fi ou USB-C: instale o Vitral, leia um QR e estenda a área de trabalho.',
    h1: 'Use um tablet ou celular como segundo monitor no Windows',
    lead: 'O Vitral adiciona um tablet, celular, iPad ou notebook a um PC com Windows 10 ou 11 como mais um monitor, por Wi-Fi ou cabo USB-C. O dispositivo só precisa do navegador: nada é instalado nele.',
    steps: [
      { title: 'Instale o Vitral no PC', text: 'Rode o instalador de um comando no PowerShell, ou baixe o .zip, extraia e abra o vitral.exe. O instalador não precisa de permissões de administrador. Estender a tela e liberar o firewall pedem permissões de administrador uma vez.' },
      { title: 'Permita se o Windows avisar', text: 'Esta beta ainda não é assinada. Se o Windows mostrar “O Windows protegeu o computador”, clique em “Mais informações” e depois em “Executar assim mesmo”.' },
      { title: 'Conecte o dispositivo', text: 'Coloque o tablet ou celular na mesma rede Wi-Fi do PC, ou conecte-o com um cabo USB-C.' },
      { title: 'Leia o código QR', text: 'No Vitral, escolha estender a área de trabalho ou espelhá-la e leia o código QR com o dispositivo. A tela abre no navegador dele.' },
      { title: 'Use como monitor', text: 'O Windows vê mais um monitor: arraste janelas para ele, toque e digite no dispositivo. Adicione mais dispositivos do mesmo jeito.' },
    ],
    faq: [
      { q: 'Funciona no Windows 10?', a: 'Sim. O Vitral roda no Windows 10 e no Windows 11 em PCs x86-64, e um tablet ou celular funciona como segundo monitor em ambos.' },
      { q: 'Quantos monitores posso adicionar no Windows?', a: 'Com o Vitral, vários dispositivos podem ser monitores de um mesmo PC com Windows ao mesmo tempo, cada um uma tela própria. Quantos ficam fluidos depende do computador e do Wi-Fi.' },
      { q: 'Por que o Windows avisa ao abrir o Vitral?', a: 'Esta beta do Vitral ainda não é assinada, então o Windows não reconhece o editor. O código é aberto e cada download pode ser conferido pelo SHA-256 publicado.' },
    ],
  },
  linux: {
    nav: 'Segunda tela no Linux',
    title: 'Segunda tela para Linux: GNOME, KDE Plasma, Sway, Hyprland',
    description:
      'Como usar tablet, celular ou notebook como segunda tela do Linux no GNOME, KDE Plasma, Sway ou Hyprland, por Wi-Fi ou USB-C. Grátis, código aberto.',
    h1: 'Um tablet ou celular como segundo monitor no Linux',
    lead: 'O Vitral adiciona um tablet, celular ou notebook como mais um monitor de uma área de trabalho Linux com GNOME, KDE Plasma, Sway, Hyprland ou Raspberry Pi OS. Roda no espaço do usuário: sem módulo do kernel e sem root.',
    steps: [
      { title: 'Instale o Vitral', text: 'Rode o instalador de um comando num terminal, ou baixe o .tar.gz, extraia e rode o vitral. Ele se instala só para o seu usuário.' },
      { title: 'Confira seu ambiente', text: 'Funcionam GNOME, KDE Plasma, Sway e Hyprland em PCs x86-64, e Raspberry Pi OS num Raspberry Pi 4 ou 5.' },
      { title: 'Conecte o dispositivo', text: 'Coloque o tablet ou celular na mesma rede Wi-Fi do computador, ou conecte-o com um cabo USB-C.' },
      { title: 'Leia o código QR', text: 'Abra o Vitral, escolha estender a área de trabalho ou espelhá-la e leia o código QR com o dispositivo. A tela abre no navegador dele.' },
      { title: 'Leve janelas para ele', text: 'O dispositivo é mais um monitor da área de trabalho: mova janelas para ele como para qualquer monitor, toque e digite nele.' },
    ],
    faq: [
      { q: 'O Vitral funciona no Wayland?', a: 'Sim. O Vitral funciona no GNOME, KDE Plasma, Sway e Hyprland com Wayland: no GNOME grava a tela pelo PipeWire, e no Sway e Hyprland pelo screencopy.' },
      { q: 'Preciso de root ou de um módulo do kernel?', a: 'Não. O Vitral roda só no espaço do usuário, sem módulo do kernel nem root, e o instalador o coloca nas pastas do seu próprio usuário.' },
      { q: 'Um Raspberry Pi pode ser o computador ou a tela?', a: 'As duas coisas. Um Raspberry Pi 4 ou 5 com Raspberry Pi OS pode compartilhar sua área de trabalho com o Vitral, e um Raspberry Pi com Chromium pode ser tela de outro computador.' },
    ],
  },
  wireless: {
    nav: 'Segunda tela sem fio',
    title: 'Segunda tela sem fio por Wi-Fi ou USB-C — Vitral',
    description:
      'Estenda ou espelhe a tela do PC num tablet ou celular por Wi-Fi, sem cabos, ou por USB-C para uma conexão mais estável. Criptografado e grátis.',
    h1: 'Uma segunda tela sem fio por Wi-Fi',
    lead: 'O Vitral estende ou espelha a tela de um PC com Windows ou Linux num tablet, celular ou notebook pela rede Wi-Fi local, sem cabos e sem instalar nada no dispositivo. Um cabo USB-C é uma opção para uma conexão mais estável.',
    steps: [
      { title: 'Instale o Vitral no PC', text: 'No Windows 10 ou 11, ou no Linux com GNOME, KDE Plasma, Sway ou Hyprland, com o instalador de um comando ou o download.' },
      { title: 'Use o mesmo Wi-Fi', text: 'Conecte o PC e o dispositivo à mesma rede local. A tela vai direto entre eles, criptografada, nunca por um servidor.' },
      { title: 'Leia o código QR', text: 'Leia com o dispositivo o código QR que o Vitral mostra. O navegador dele abre a tela, estendida ou espelhada.' },
      { title: 'Ouça e toque', text: 'O som do PC toca no dispositivo, e você pode tocar, rolar e digitar nele.' },
      { title: 'Ou use um cabo USB-C', text: 'Para uma conexão mais estável, conecte o dispositivo com um cabo USB-C e ative nele o compartilhamento por USB (ancoragem): o Vitral passa a usar o cabo, sem Wi-Fi.' },
    ],
    faq: [
      { q: 'A conexão sem fio é segura?', a: 'Sim. O Vitral criptografa a conexão de ponta a ponta com ML-KEM-768 e X25519, os dispositivos são pareados antes de conectar e não existe modo sem criptografia.' },
      { q: 'Por que usar um cabo USB-C em vez do Wi-Fi?', a: 'Um cabo USB-C é mais rápido e estável que o Wi-Fi: nenhum outro dispositivo o compartilha e nada se perde nele. O Vitral reconhece o cabo sozinho e não precisa de driver para ele.' },
      { q: 'Posso espelhar a tela em vez de estender?', a: 'Sim. Com o Vitral cada dispositivo pode receber uma tela própria, que estende a área de trabalho, ou uma cópia de uma tela que o PC já tem.' },
    ],
  },
};

export default pt;
