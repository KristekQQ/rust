# Karambol VR

Nativní hra pro jednoho hráče na Questu. Používá OpenXR z `native/rim`
a původní klub z Ping Pong VR včetně deště a výhledu na město.
Má vlastní balíček `cz.kristek.karambol`. Stůl má plochu 2,44 × 1,22 m bez kapes.

## Strk oběma rukama

1. Dej levou ruku 35 až 60 cm před pravou. Obě drž přibližně stejně vysoko.
2. **Ovladače** — drž obě boční tlačítka pod prostředníky. Přední spouště
   nech volné. **Holé ruce** — odlož ovladače, ukaž brýlím obě otevřené
   ruce a na každé spoj palec s ukazovákem. Pořadí je libovolné.
3. Přesuň se k bílé. Při uchopení špička přesahuje levou ruku o 24 cm.
   Miř jejich spojnicí. Posunem do strany nebo změnou výšky se mění
   bod zásahu. Pokud vodítko zmizí, špička míří mimo bílou.
4. Levou ruku nech jako oporu. Pravou stáhni o 8 až 12 cm k sobě a
   plynule ji posuň podél tága asi 5 cm za původní polohu. Drž úchop
   až do kontaktu. Sílu určuje rychlost u bílé, tágo klouže levou rukou.
5. Uvolněním úchopu před kontaktem strk zrušíš. Pro další strk po
   zastavení koulí tágo znovu uchop. Po ztrátě sledování otevři obě ruce.

Ruce zůstávají na měřených pozicích i bez tága. Paže používají odhad
ramen a loktů z polohy hlavy a zápěstí. Tágo prochází přes oba úchopy,
ke kouli se samo nepřisune. U mantinelu mírně zvedni zadní ruku,
jinak může násada procházet mantinelem. Kolize dřeva s tágem se nepočítá.

## Pohyb a ukázka AI

Vlastní kroky a náklon hlavy se přenášejí v poměru 1 : 1.
Levou páčkou můžeš navíc chodit ve směru pohledu a do stran, pravou otočíš
pohled po 30° kolem své hlavy. Umělý pohyb zastaví mantinel a stěny.
Chodit a otáčet se můžeš i s oběma bočními tlačítky stisknutými.
Pohyb páčkami nepřidává rychlost strku. Při vedeném míření předními
spouštěmi slouží páčky k nastavení zásahu a úhlu.
Po strku nebo obnovení sledování vrať páčky na střed.

Drž **levou spoušť** a klepni na **A** pro ukázku AI. Stůl můžeš obcházet
i během její hry. Krátkým **A** se vrátíš k vlastní partii se stejnou polohou
koulí a skóre. Ukázka sdílí výběr strků s `examples/karambol/src/player.rs`.

## Vedený strk předními spouštěmi

Po nasazení se na chvíli podívej rovně před sebe. Hra čeká na vzpřímenou
polohu brýlí aspoň 1 m nad podlahou, stabilní po dobu 0,2 s. Potom se
stůl ukotví v prostoru a můžeš se k němu sklonit. Při systémovém
vystředění dlouhým stiskem tlačítka Meta nebo po probuzení se vrátíš
k přednímu mantinelu bez restartu partie.
Bílou zasáhni při jednom strku žlutou i červenou v libovolném pořadí.
Dostaneš bod. Minutí přeruší sérii. Hraje se bez časového limitu.
Z úvodní pozice zkus středně rychlý strk rovně podél delší strany.

1. Miř pravým ovladačem. Pro obouruční míření dej levou ruku před pravou
   a drž levou spoušť. Směr určí spojnice obou ovladačů.
2. Drž levou spoušť a po chůzi nech levou páčku vrátit na střed. Pak jí vyber
   místo kontaktu. Červený bod na bílé kouli vpravo na tabuli ukazuje místo zásahu.
   Nahoru přidá horní rotaci, dolů zpětnou, do stran boční.
   Pravou spouští rotaci uložíš. Po zamíření už stačí mít v záběru pravou ruku.
3. Drž pravou spoušť a před nápřahem dolaď směr pravou páčkou do stran
   až o 15° na každou stranu. Pomalé doladění vyžaduje jen malé vychýlení.
   Tabule ukazuje korekci v desetinách stupně. Kroužek na sukně označuje
   střed bílé při prvním dotyku s koulí (zlatý) nebo s mantinelem (světlý).
   Jakmile se ti směr líbí, vrať páčku na střed. Úhel zůstane nastavený.
4. Stáhni pravou ruku aspoň 3 cm dozadu. Zavibrování potvrdí zamknutí úhlu.
   Potom plynule strč v původním směru ruky přibližně 5 cm za výchozí polohu.
   Sílu určuje rychlost u bílé. Puštěním spouště před zásahem strk zrušíš.
5. Po strku pravou spoušť pusť. Počkej, až koule zastaví.

Krátké **A** obrátí směr hry o 180°. Rukou dál pohybuj stejně.
Podržení samotného **A** na 1,2 s rozehraje novou hru v aktuálním režimu.
**B** nebo **Y** zobrazí na tabuli ovládání. Další stisk nebo zamknutí směru návod zavře.
Při obcházení stolu se tabule přemístí na protější stěnu. Ukazuje body, sérii,
počet strků a nejlepší sérii. Po zásahu jedné koule pojmenuje tu zbývající.

Pouze vedený režim má virtuální oporu tága u bílé.
Simulace hledá okamžik srážky koulí a kontaktu s mantinelem, přenáší rotaci
třením a přechází ze smyku do valení. Koeficienty jsou odhadnuté.
Samostatný model massé a kolizí tága s vybavením místnosti hra nemá.

## Skok a zpětná rotace

Při přímém úchopu nastav sklon zvednutím pravé ruky už před sevřením.
Místo zásahu pak dolaď podle červeného bodu na tabuli. Pro spodní zásah
posuň obě ruce mírně níž, pro horní výš. Následující pokyny k páčce
a zamknutí platí pro vedený strk předními spouštěmi.

* Pro zpětnou rotaci vychyl levou páčku částečně dolů. Při vedeném strku bez páčky stačí
  snížit pravou ruku, aby spojnice rukou stoupala dopředu asi o 15°.
* Při vychýlení úplně dolů nebo snížení pravé ruky asi o 24° může při
  rychlém strku špička podklouznout a bílou podebrat. Hra na to upozorní.
* Pro skok odrazem od sukna zvedni pravou ruku. Nech levou páčku uprostřed.
  Zkus držet pravou ruku 35 cm nad levou a 25 cm za ní. Zamkni směr,
  stáhni pravou ruku šikmo nahoru a strč po stejné přímce vpřed a dolů.
  Výška závisí na rychlosti. Vodítko ukazuje směr na stole. Při strmém
  míření se kroužek prvního kontaktu schová.
* Přeskočená koule se bez dotyku nepočítá. Pokud některá koule vyletí
  přes mantinel, vrátí se na volnou značku a strk je bez bodu.

Simulace měří úhel spojnice rukou a rychlost po její ose. Virtuální opora
stabilizuje malý sklon do 4° a převádí snížení zadní ruky na zásah pod
středem. Model špičky omezuje tangenciální impuls třením. Let počítá
s gravitací 9,81 m/s², bez odporu vzduchu. Srážky a dopady řeší uvnitř
kroků dlouhých nejvýše 1/720 s. Tření špičky, pružnost sukna a mez
pro ukončení drobných odskoků jsou aproximace.

## Sestavení a kontrola

Z adresáře `native/karambol` se standardním nastavením Rustu, Android SDK 35,
NDK 27.2 a JDK spusť

```sh
cargo test --locked --lib
cargo run --locked --bin preview -- ../../output/karambol
KARAMBOL_OPTICAL_ONLY=1 cargo run --locked --bin preview -- ../../output/karambol/hands
KARAMBOL_LIVE_ONLY=1 cargo run --locked --bin preview -- ../../output/karambol/grips
for mode in hands grips controllers scoop; do
  KARAMBOL_JUMP_ONLY=$mode cargo run --locked --bin preview -- ../../output/karambol/jumps
done
./build.sh
```

Náhled používá Vulkan, na Macu přes MoltenVK. Simuluje vstupy ovladačů,
vykresluje obě oči a kontroluje strk při výpadku levé ruky, bod, zastavení,
restart, jemnou korekci, zrušení a obrácení strku,
přepnutí ukázky AI i přesun po straně stolu k zadnímu mantinelu.
Vývojové APK vznikne v `output/karambol/Karambol-VR.apk` v kořeni repozitáře.
Soubor `debug.keystore` v tomto adresáři zachovej pro aktualizace stejné instalace.
