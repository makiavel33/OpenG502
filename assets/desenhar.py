import re,sys
A='/mnt/project-files/macro-mouse/assets/'
CSS='''.body{fill:#25282e;stroke:#0c0e11;stroke-width:5;stroke-linejoin:round}.palm{fill:url(#p);stroke:#0c0e11;stroke-width:4;stroke-linejoin:round}.gloss{fill:#0d0f12;stroke:#000;stroke-width:3;stroke-linejoin:round}.ln{stroke:#8b929c;stroke-width:3.5;fill:none;stroke-linecap:round}.k{fill:#2b2e34;stroke:#000;stroke-width:4;stroke-linejoin:round}.click{fill:#f7f8fa;stroke:#0c0e11;stroke-width:4;stroke-linejoin:round}.g{fill:#19a9e2;stroke:#06384f;stroke-width:4;stroke-linejoin:round}.silver{fill:#1d1f23;stroke:#0c0e11;stroke-width:3;stroke-linejoin:round}.wing{fill:#15171b;stroke:#0c0e11;stroke-width:4;stroke-linejoin:round}.led{fill:#22b4ea}.tex{stroke:#3a3f47;stroke-width:3;fill:none}.co{stroke:#4b5563;stroke-width:3;fill:none}.dot{fill:#fff;stroke:#07264a;stroke-width:4}.h{fill:#15181d;font-weight:700}.s{fill:#374151}'''
def svg(w,h,title,body): return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" font-family="Inter, DejaVu Sans, sans-serif"><title>{title}</title><defs><linearGradient id="p" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#ffffff"/><stop offset="1" stop-color="#dfe2e7"/></linearGradient><style>{CSS}</style></defs><rect width="{w}" height="{h}" fill="#d9dfe6"/>{body}</svg>'''
def call(pts,name,sub,side,fs):
    d='M'+'L'.join(f'{x} {y}' for x,y in pts); x,y=pts[-1]; dx=-14 if side=='l' else 14
    a='end' if side=='l' else 'start'
    return f'<path class="co" d="{d}"/><circle class="dot" cx="{pts[0][0]}" cy="{pts[0][1]}" r="{fs*.27:.0f}"/><text class="h" x="{x+dx}" y="{y+2}" font-size="{fs}" text-anchor="{a}">{name}</text><text class="s" x="{x+dx}" y="{y+fs*.95:.0f}" font-size="{fs*.72:.0f}" text-anchor="{a}">{sub}</text>'
TOP='''
<path d="M445 -10V190" stroke="#1a1c20" stroke-width="32"/>
<path class="body" d="M402 123L247 182L188 312L157 360L166 440L150 480L160 615L130 650Q98 700 82 800L77 900L105 937L200 1040Q240 1090 262 1145Q290 1200 350 1243L455 1275L470 1262Q488 1254 500 1258L522 1272L570 1266Q680 1220 730 1130Q770 1050 772 970L775 850L745 600L737 340Q730 285 668 218L497 115L503 190H411Z"/>
<path class="wing" d="M160 615L130 650Q98 700 82 800L77 900L105 937L108 800Q112 730 152 690Z"/>
<path class="gloss" d="M411 187H502L530 330L543 540L700 610L692 640L540 592L440 634L215 742L208 712L428 612L432 560L415 380Z"/>
<path class="palm" d="M215 742L440 634L540 592L690 641L700 700L692 800L740 862L772 960Q770 1050 730 1130Q680 1220 570 1266L522 1272L497 1060L484 985Q475 965 430 950L312 908Q262 885 240 838Z"/>
<path class="gloss" d="M240 838Q262 885 312 908L430 950Q475 965 484 985L497 1060L522 1272L500 1258Q488 1254 470 1262L455 1275L465 1010Q464 988 440 975L300 915Q250 890 226 845Z"/>
<path id="btn-left" class="click" d="M402 123L250 182L243 330L237 505L216 527L268 640L428 572L415 400L403 200Z"/>
<path id="btn-right" class="click" d="M497 115L662 214Q694 290 704 380L710 480L708 612L543 536L534 380L525 260Z"/>
<path class="ln" d="M400 130L245 300M412 288L244 330M396 294L410 372M240 370L412 466M238 490L412 494M296 494L240 570M296 494L256 612M296 494L322 616M424 545L372 594M508 150L640 214M515 250L600 240M530 300L704 400M532 330L690 450M536 360L660 588M538 470L610 562"/><path d="M432 220L428 203L440 210L446 197L456 208L462 193L470 208L480 197L486 210L498 203L494 220Z" fill="none" stroke="#9aa1ab" stroke-width="3"/><path class="silver" d="M166 440L262 652L208 702L192 600Z"/>
<path d="M196 545l16 -14M204 580l18 -16M211 616l20 -18" stroke="#22b4ea" stroke-width="7"/>
<path id="btn-g8" class="k" d="M247 182L243 322L160 358L188 312Z"/>
<path id="btn-g7" class="k" d="M157 362L182 342L242 330L237 503L218 528L166 440Z"/>
<path id="btn-g6" class="g" d="M153 450L166 440L168 466L152 482Z"/><path id="btn-g5" class="g" d="M150 480L166 456L184 560L200 658L176 666L160 612Z"/>
<path id="btn-g4" class="g" d="M173 682L200 668L222 750L236 843L216 842L196 800Z"/>
<rect x="430" y="235" width="80" height="165" rx="14" fill="#000"/>
<rect id="btn-wheel" fill="#b9bdc4" stroke="#000" stroke-width="4" x="441" y="245" width="58" height="147" rx="16"/>
<path d="M443 268h54M443 293h54M443 318h54M443 343h54M443 368h54" stroke="#4a4e56" stroke-width="6"/>
<path id="wheel-lock" d="M445 425H517L515 485L448 479Z" fill="#19a9e2" stroke="#06384f" stroke-width="4"/>
<path id="btn-g9" class="g" d="M447 500H518L513 565L500 580L462 572Z"/>
<path id="led-logo" class="led" d="M352 736A52 52 0 0 0 352 840V818A30 30 0 0 1 352 758ZM352 778L402 782V830H380L379 802L352 801Z"/>
'''
c=[([(330,300),(150,70),(20,70)],'Clique esquerdo','botão grande','l'),([(212,285),(20,215)],'G8','borda do clique, à frente','l'),([(200,390),(20,360)],'G7','borda do clique, atrás','l'),([(160,462),(20,505)],'G6','só a ponta aparece daqui','l'),([(172,580),(20,640)],'G5','polegar, à frente','l'),([(206,760),(20,775)],'G4','polegar, atrás','l'),
([(610,290),(720,70),(860,70)],'Clique direito','botão grande','r'),([(470,300),(640,215),(860,215)],'Roda','apertar, inclinar para os lados','r'),([(482,455),(640,360),(860,360)],'Trava da roda','mecânica, não é programável','r'),([(482,535),(660,505),(860,505)],'G9','atrás da trava','r')]
top=svg(1840,1420,'G502 Hero visto de cima','<g transform="translate(500,80)">'+TOP+''.join(call(p,n,s,d,36) for p,n,s,d in c)+'</g><text class="s" x="40" y="1395" font-size="28">O G6 fica quase todo escondido na lateral. Veja a vista do lado do polegar.</text>')
SIDE='''
<path d="M45 165Q110 215 175 245" stroke="#1a1c20" stroke-width="42" fill="none"/>
<path class="body" d="M122 308L135 298L185 212L270 168L480 118L740 92Q900 90 1080 130Q1215 170 1400 280Q1600 420 1750 620Q1870 800 1890 910Q1892 1000 1860 1045L1785 1075L1780 1112Q1700 1185 1580 1208Q1500 1205 1440 1165Q1360 1090 1280 1088Q1200 1100 1080 1150L930 1192L700 1120L600 1000L530 900L510 825L380 745L160 375L128 345Z"/>
<path class="wing" d="M530 900L540 1000Q550 1035 590 1060L830 1195Q870 1206 930 1192L660 1042Q635 1020 630 958Z"/>
<path class="click" d="M270 180L275 166L480 118L740 92Q900 90 1080 130L1190 180L1020 190L760 165L480 175Z" id="btn-right"/>
<path class="gloss" d="M700 200L770 140L1010 170L1080 205L1040 290L945 268Z"/>
<path class="palm" d="M1080 205L1210 183L1400 280Q1600 420 1750 620Q1870 800 1890 910Q1892 1000 1860 1045L1830 1040Q1780 930 1700 810Q1620 680 1550 605Q1500 575 1440 592L1200 695Q1130 725 1070 712L915 660Q920 520 985 380Z"/>
<path class="gloss" d="M1070 712Q1130 725 1200 695L1440 592Q1500 575 1550 605Q1620 680 1700 810Q1780 930 1830 1040L1860 1045L1785 1075Q1740 960 1660 830Q1580 690 1530 640Q1500 615 1460 625L1200 733Q1130 760 1070 750Z"/>
<path class="gloss" d="M945 266L1040 288L985 380Q920 520 915 660L858 640L880 468Z"/>
<path d="M465 172Q500 62 600 60Q705 66 742 160L690 188Q580 160 465 172Z" fill="#b9bdc4" stroke="#000" stroke-width="4" id="btn-wheel"/>
<path d="M515 118l22 50M556 82l24 78M604 66l30 98M655 82l28 88M698 112l24 56" stroke="#4a4e56" stroke-width="9"/>
<path id="btn-left" class="click" d="M185 210Q240 185 300 180Q520 172 760 215L945 265L880 466L640 408L360 340L135 298Z"/>
<path class="ln" d="M300 182L215 312M470 178L300 326M470 178L520 366M560 186L700 412M740 214L560 372M740 214L850 442M930 262L760 434"/><path d="M765 182L820 132L897 138L890 190L842 208Z" id="wheel-lock" fill="#19a9e2" stroke="#06384f" stroke-width="4"/>
<path id="btn-g9" class="g" d="M878 212L912 178L1012 196L1022 234L990 262Z"/>
<path class="gloss" d="M632 408L880 446L872 466L634 470Z"/>
<path class="gloss" d="M300 456L340 480L430 492L480 536L443 562L470 620L380 572Z"/>
<path id="btn-g8" class="k" d="M123 306L290 328L364 340L306 402L300 455L180 387L128 345Z"/>
<path id="btn-g7" class="k" d="M364 340L632 406V470H316L306 440V402Z"/>
<path class="silver" d="M428 493L880 470L850 640Z"/>
<path d="M640 520l22 34M698 518l30 52M762 524l38 66" stroke="#22b4ea" stroke-width="12"/>
<path id="btn-g5" class="g" d="M443 562L475 538L768 634L760 716L718 726L492 652Z"/>
<path id="btn-g4" class="g" d="M766 692L782 646L1060 714L1076 746L1032 779L984 774L768 722Z"/>
<path id="btn-g6" class="g" d="M380 575L442 592L490 655Q575 750 618 852L594 862L500 826L430 725L380 645Z"/>
<path class="tex" d="M600 740Q680 850 710 920M680 755Q760 850 800 940M760 765Q850 850 900 950M850 800Q920 870 960 940M620 790L830 780M650 840L900 830M690 890L960 890"/>
<path id="led-logo" class="led" transform="translate(1160 500) matrix(1.2 -1.1 1.2 1.25 0 0) translate(-352 -788)" d="M352 736A52 52 0 0 0 352 840V818A30 30 0 0 1 352 758ZM352 778L402 782V830H380L379 802L352 801Z"/>
'''
s=[([(420,250),(420,-40),(250,-40)],'Clique esquerdo','botão grande','l'),([(610,110),(640,-90)],'Roda','apertar e inclinar','r'),([(955,215),(1080,20),(1180,20)],'G9','atrás da roda','r'),([(215,350),(20,470),(-60,470)],'G8','borda do clique, à frente','l'),([(470,430),(330,520),(150,640),(-60,640)],'G7','borda do clique, atrás','l'),([(480,730),(200,820),(-60,820)],'G6','embaixo e à frente do G5','l'),([(690,665),(690,1290),(560,1290)],'G5','polegar, à frente','l'),([(920,735),(920,1290),(1050,1290)],'G4','polegar, atrás','r')]
side=svg(2760,1660,'G502 Hero, lado do polegar','<g transform="translate(760,190)">'+SIDE+''.join(call(p,n,t,d,56) for p,n,t,d in s)+'</g>')
open(A+'g502-hero.svg','w').write(top);open(A+'g502-hero-lateral.svg','w').write(side)
