# Le monde selon le boson de Higgs

Le lore de 2020 dit : « le boson de Higgs définit le NUMÉRO de l'univers ». Rosa, elle, dit : « vous vous déplacez de l'univers H702 à l'univers A304 ».
Et encore : « Higgs nul = pas de masse = seule voie : la vitesse de la lumière ».

Le code (`src/univers.rs`, sans Bevy) : `Univers::depuis_code("H702")`, puis `u.bloc(x, y, z)`. 1 bloc = 1 bion de 16 mm.

## Le code d'un univers

- **Une lettre + 3 chiffres.** Le nombre n (000 à 999) donne le facteur de Higgs h = v / v_nous, où v_nous ≈ 246 GeV.
- **h = 10^((n − 500) / 250)**, et h = 0 exactement pour n = 000. L'échelle est logarithmique et h monte avec n : n = 500 donne h = 1 (notre univers), n = 250 donne 0,1, n = 750 donne 10, n = 999 donne environ 99.
- **La lettre** choisit la famille de mécanique (la table reste ouverte : sans lumière, sans son, fractal, 2D… ; en v0, toutes les lettres sont « cubique »). Elle entre déjà dans la graine : A500 et B500 ont la même physique, mais pas le même monde.
- **La graine** est un hachage stable du code (FNV-1a 64 bits). Le même code donne toujours le même monde, bloc par bloc, sur toutes les machines.
- **Les seuils en n** : h < 0,4 ⇔ n ≤ 400 ; h > 5 ⇔ n ≥ 675.

## La table

| code | h | régime | ce qu'on voit |
|---|---|---|---|
| A000 | 0 | ✧ lumière | des rubans de lumière dans le noir, pas de sol, pas de gravité ; on file à vitesse fixe sans pouvoir s'arrêter, on ne fait que tourner |
| A304 | 0,16 | ⊙ neutrons | un sol de neutronium sombre, presque plat, sans eau ni grotte ; gravité × 0,25 (la borne basse) |
| K430 | 0,52 | ◎ chimie | des continents hauts et larges (relief ≈ 39, collines ≈ 180 blocs), beaucoup d'îles flottantes ; gravité × 0,52 |
| M500 | 1 | ◎ chimie | notre univers : mers, plages, prairies, déserts, neige en altitude, grottes ; gravité × 1 |
| B620 | 3,02 | ◎ chimie | un terrain plus plat et plus serré (relief ≈ 16, collines ≈ 32 blocs), des grottes étroites ; gravité × 2,5 (la borne haute) |
| H702 | 6,43 | ○ hydrogène | du vide, des îles de glace en lentilles, des nuages vers 24 à 72 ; si on tombe : retour au départ |
| Z999 | 99 | ○ hydrogène | du vide, des îles de glace minuscules et nombreuses (l'échelle ∝ 1/h touche sa borne) |

La planche (`cargo run --release --no-default-features --bin apercu -- <dossier>/`) montre ces sept univers vus de dessus, en traits pâles sur fond noir : les courbes de niveau, les côtes, les bords des îles, les rubans. En dessous, la règle du Higgs : n de 0 à 999, avec les deux seuils.

## Le réel (● dans le code)

- **La masse des particules élémentaires est proportionnelle à v.** Les électrons, les quarks, les bosons W et Z la tiennent de leur couplage au champ de Higgs (pour l'électron : m_e = y_e · v / √2). Donc m_e ∝ h.
- **La taille des atomes est proportionnelle à 1/h.** Le rayon de Bohr vaut a₀ = ħ / (m_e c α) ≈ 52,9 pm, et il est proportionnel à 1 / m_e. À h = 0,16 un atome mesure environ 320 pm, à h = 6,4 environ 8 pm.
- **Le proton tient sa masse de la force forte, presque pas du Higgs.** L'énergie des gluons et du confinement (Λ_QCD) fait l'essentiel de ses 938 MeV. Seule la part « quarks » (le terme sigma pion-nucléon, σ_πN ≈ 40 à 60 MeV) suit h (**à vérifier**). La masse de la matière ordinaire bouge donc peu avec h.
- **h = 0 : rien n'a de masse.** Toutes les particules élémentaires vont à la vitesse de la lumière : pas d'atomes, pas de chimie.
- **La fenêtre habitable** vient d'Agrawal, Barr, Donoghue et Seckel, *The anthropic principle and the mass scale of the Standard Model*, Phys. Rev. D 57, 5480 (1998). **Les chiffres sont des ordres de grandeur, À VÉRIFIER dans l'article :**
  - **en dessous de h ≈ 0,4**, le proton devient plus lourd que le neutron. L'hydrogène ne tient plus (l'atome capture son électron, p + e → n + ν), et il reste un monde de neutrons, sans chimie ;
  - **au-dessus de h ≈ 5**, même les neutrons liés dans les noyaux se désintègrent. Il ne reste que l'hydrogène, sans chimie complexe ;
  - **entre les deux** : la chimie, l'eau, la vie.
- **Un modèle jouet de m_n − m_p** (`delta_np_mev`, **à vérifier**). Δ ≈ 2,29 · h − 1,0 MeV : une part « quarks » qui suit le Higgs, moins une part électromagnétique constante (ordres de grandeur des calculs sur réseau). Il redonne 1,29 MeV à h = 1. Δ s'annule vers h ≈ 0,44, et l'hydrogène capture son électron dès que Δ < m_e, vers h ≈ 0,56. Δ dépasse environ 8 MeV (l'ordre de l'énergie de liaison par nucléon) vers h ≈ 4 à 5. Le jeu garde les seuils ronds 0,4 et 5.

## L'invention de jeu (◇ dans le code, assumée)

- **Quatre régimes** : Lumière (h = 0), Neutrons (h < 0,4), Chimie (0,4 ≤ h ≤ 5), Hydrogène (h > 5). Le régime l'emporte sur les règles continues : un monde de neutrons est plat et dense, même si son h est petit.
- **La gravité est proportionnelle à h**, bornée entre 0,25 et 2,5 fois la nôtre (24 blocs/s²) ; elle vaut 0 dans Lumière. *Le réel dit presque l'inverse* : la masse vient surtout de la force forte, donc la gravité d'une planète changerait à peine. Le jeu exagère exprès, pour qu'on sente le Higgs.
- **Le saut** monte moins haut quand la gravité est forte, mais pas autant que la physique le voudrait : H = 1,25 · √(g_nous / g) bloc. Une marche d'un bloc se monte toute seule.
- **La densité de la matière est proportionnelle à h.** Le réel dirait plutôt h³, puisque la matière vaut m_p / a₀³ ; le cube serait injouable. Quand h monte, le terrain devient plus plat et plus compact (relief ∝ 1/√h). Quand h descend, il devient plus haut et plus aéré : des grottes plus larges, et des îles flottantes sous h = 1.
- **L'échelle des structures est proportionnelle à 1/h** : des atomes plus grands donnent des collines plus larges (96 / h blocs, bornée entre 12 et 400).
- **Ce que chaque régime montre :**
  - **Chimie** : l'eau (la mer au niveau 0), des biomes (prairie, désert, froid avec banquise), la neige en altitude, des grottes ;
  - **Neutrons** : un terrain sombre, très dense, presque plat, sans eau ;
  - **Hydrogène** : des nuages et des îles de glace dans le vide ;
  - **Lumière** : des rubans de lumière, pas de sol. Le joueur flotte à la vitesse fixe c du jeu (12 blocs/s) et ne peut pas s'arrêter.
- **Le cocon** : passer d'un univers à l'autre, par un code au hasard ou saisi. Tout se régénère.

## Dans le jeu

À l'écran de départ, ◈ mode puis ∞ monde. On entre dans M500.

- **Commandes** : WASD (les touches de l'écran ⌨ touches) pour marcher, ␣ pour sauter, Q E (ou la souris tenue) pour tourner la caméra, la molette pour le zoom.
- **Le cocon** : M pour un univers au hasard, ⏎ ou « / » pour saisir un code. Esc ramène au départ.
- **Le monde** : des morceaux de 32 × 32 × 32 blocs, générés dans des fils à part et maillés (seules les faces visibles, fusionnées en grands rectangles). Le style chill-tekk : des faces sombres, un contour pâle par bloc et un second contour emboîté, un brouillard noir au loin.
- **L'origine flotte** : le rendu est recentré sur le joueur tous les 256 blocs, la physique compte en f64.
- **La survie** et ses parties ne changent pas.
- **v0 ne modifie pas les blocs**, donc rien n'est sauvé. Plus tard, seules les modifications du joueur seront gardées, en tsoins.

Les tests : `cargo test --lib --no-default-features`. Ils vérifient le déterminisme, que n = 500 donne h = 1, que n = 000 donne Lumière, les seuils, le maillage (les faces, la fusion, le sens des triangles), et que le point de départ est sur du solide.
