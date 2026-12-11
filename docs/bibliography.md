# Bibliography

A citation tag such as `Lubachevsky1989 p:112` names a document by its
key and a page in that document. This file gives the bibliographic
entry for each key. The citation guard
(`crates/cellgov_testkit/tests/citation_guard.rs`) holds the list of
keys and the page grammar of each document. Its test fails when a key
has no entry here, or when an entry names an unknown key.

- A page number in a tag is the printed page of the copy described
  here: the edition or revision of a manual, or the version of a paper.
- Each entry comes from the title page and the running headers of that
  copy.
- A "Copy" line describes a copy that is not the version of record,
  such as an author version or a preprint.
- When a copy prints no year, the entry gives the key's year and says
  so.
- A web-page alias carries its archived snapshot URL in the guard, so
  it has no entry here.

## Manuals and specifications

### `AltiVec-PEM`

Freescale Semiconductor. *AltiVec Technology Programming Environments
Manual*. Document ALTIVECPEM, Rev. 3, April 2006.

### `AltiVec-PIM`

Freescale Semiconductor. *AltiVec Technology Programming Interface
Manual*. Document ALTIVECPIM/D, Rev. 0, June 1999.

### `CBE-Handbook`

International Business Machines Corporation, Sony Computer
Entertainment Incorporated, and Toshiba Corporation. *Cell Broadband
Engine Programming Handbook*. Version 1.1, 24 April 2007.

### `CBEA`

International Business Machines Corporation, Sony Computer
Entertainment Incorporated, and Toshiba Corporation. *Cell Broadband
Engine Architecture*. Version 1.01, 3 October 2006.

### `EHCI`

Intel Corporation. *Enhanced Host Controller Interface Specification for
Universal Serial Bus*. Revision 1.0, 12 March 2002.

### `OHCI`

Compaq, Microsoft, and National Semiconductor. *OpenHCI: Open Host
Controller Interface Specification for USB*. Release 1.0a, 14 September
1999.

### `PowerISA-3.1`

International Business Machines Corporation. *Power ISA*. Version 3.1,
2020.

Copy: the local library holds no copy of this manual, so this entry is
not checked against a title page. The PPU implements the PowerPC 2.02
books (`PPC-Book1`, `PPC-Book2`, `PPC-Book3`).

### `PPC-Book1`

International Business Machines Corporation. *PowerPC User Instruction
Set Architecture*, Book I. Version 2.02, 28 January 2005.

### `PPC-Book2`

International Business Machines Corporation. *PowerPC Virtual
Environment Architecture*, Book II. Version 2.02, 28 January 2005.

### `PPC-Book3`

International Business Machines Corporation. *PowerPC Operating
Environment Architecture*, Book III. Version 2.02, 28 January 2005.

### `SPU-ISA`

International Business Machines Corporation, Sony Computer
Entertainment Incorporated, and Toshiba Corporation. *Synergistic
Processor Unit Instruction Set Architecture*. Version 1.2, 27 January
2007.

## Papers

### `Abdulla2017`

Parosh Aziz Abdulla, Stavros Aronis, Bengt Jonsson, and Konstantinos
Sagonas. "Source Sets: A Foundation for Optimal Dynamic Partial Order
Reduction." *Journal of the ACM*, Article 42, April 2017.

Copy: author version. Its volume, issue, and DOI fields are
placeholders.

### `Abdulla2019`

Parosh Aziz Abdulla, Mohamed Faouzi Atig, Bengt Jonsson, Magnus Lång,
Tuan Phong Ngo, and Konstantinos Sagonas. "Optimal Stateless Model
Checking for Reads-From Equivalence under Sequential Consistency."
*Proceedings of the ACM on Programming Languages* 3, OOPSLA, Article
150, October 2019. <https://doi.org/10.1145/3360576>

### `Abdulla2024`

Parosh Aziz Abdulla, Mohamed Faouzi Atig, Sarbojit Das, Bengt Jonsson,
and Konstantinos Sagonas. "Parsimonious Optimal Dynamic Partial Order
Reduction." 2024 (the key's year).

Copy: author version. It prints no venue and no year.

### `Aharoni2003`

Merav Aharoni, Sigal Asaf, Laurent Fournier, Anatoly Koifman, and Raviv
Nagel. "FPgen: A Test Generation Framework for Datapath Floating-Point
Verification." IEEE, 2003. ISBN 0-7803-8236-6.

Copy: it prints no conference name.

### `Albert2019`

Elvira Albert, Maria Garcia de la Banda, Miguel Gómez-Zamalloa, Miguel
Isabel, and Peter J. Stuckey. "Optimal Context-Sensitive Dynamic
Partial Order Reduction with Observers." *Proceedings of the 28th ACM
SIGSOFT International Symposium on Software Testing and Analysis (ISSTA
'19)*, Beijing, July 2019. <https://doi.org/10.1145/3293882.3330565>

### `Armstrong2019`

Alasdair Armstrong, Thomas Bauereiss, Brian Campbell, Alastair Reid,
Kathryn E. Gray, Robert M. Norton, and others. "ISA Semantics for
ARMv8-A, RISC-V, and CHERI-MIPS." *Proceedings of the ACM on
Programming Languages* 3, POPL, Article 71, January 2019.
<https://doi.org/10.1145/3290384>

### `Aronis2018`

Stavros Aronis, Bengt Jonsson, Magnus Lång, and Konstantinos Sagonas.
"Optimal Dynamic Partial Order Reduction with Observers." *TACAS 2018*,
LNCS 10806, pages 229-248, 2018.
<https://doi.org/10.1007/978-3-319-89963-3_14>

### `Bala2000`

Vasanth Bala, Evelyn Duesterwald, and Sanjeev Banerjia. "Dynamo: A
Transparent Dynamic Optimization System." *PLDI 2000*, Vancouver, 2000.
ISBN 1-58113-199-2.

### `Bansal2006`

Sorav Bansal and Alex Aiken. "Automatic Generation of Peephole
Superoptimizers." *ASPLOS '06*, San Jose, October 2006.

### `Black1999`

J. Black, S. Halevi, H. Krawczyk, T. Krovetz, and P. Rogaway. "UMAC:
Fast and Secure Message Authentication." 4 August 1999.

Copy: the full version. The proceedings version appears in *Advances
in Cryptology: CRYPTO '99*.

### `Boldo2015`

Sylvie Boldo, Jacques-Henri Jourdan, Xavier Leroy, and Guillaume
Melquiond. "Verified Compilation of Floating-Point Computations."
*Journal of Automated Reasoning*. 2015 (the key's year).

Copy: submitted manuscript. It prints no volume and no year.

### `Brunthaler2010`

Stefan Brunthaler. "Efficient Interpretation using Quickening." *DLS
2010*, Reno/Tahoe, Nevada, 18 October 2010. ISBN 978-1-4503-0405-4.

### `CarterWegman1979`

J. Lawrence Carter and Mark N. Wegman. "Universal Classes of Hash
Functions." *Journal of Computer and System Sciences* 18, pages
143-154, 1979.

### `Chalupa2018`

Marek Chalupa, Krishnendu Chatterjee, Andreas Pavlogiannis, Nishant
Sinha, and Kapil Vaidya. "Data-Centric Dynamic Partial Order
Reduction." *Proceedings of the ACM on Programming Languages* 2, POPL,
Article 31, January 2018. <https://doi.org/10.1145/3158119>

Copy: arXiv:1610.01188v6.

### `Chen2013`

Yang Chen, Alex Groce, Chaoqiang Zhang, Weng-Keen Wong, Xiaoli Fern,
Eric Eide, and John Regehr. "Taming Compiler Fuzzers." *Proceedings of
the 34th ACM SIGPLAN Conference on Programming Language Design and
Implementation (PLDI)*, June 2013.

Copy: author version.

### `Chen2018`

Tsong Yueh Chen, Fei-Ching Kuo, Huai Liu, Pak-Lok Poon, Dave Towey, T.
H. Tse, and Zhi Quan Zhou. "Metamorphic Testing: A Review of Challenges
and Opportunities." *ACM Computing Surveys* 51(1), Article 4, January
2018. <https://doi.org/10.1145/3143561>

### `Clarke2003`

Dwaine Clarke, Srinivas Devadas, Marten van Dijk, Blaise Gassend, and
G. Edward Suh. "Incremental Multiset Hash Functions and Their
Application to Memory Integrity Checking." 2003 (the key's year).

Copy: it prints no venue and no year.

### `CotaCarloni2019`

Emilio G. Cota and Luca P. Carloni. "Cross-ISA Machine Instrumentation
using Fast and Scalable Dynamic Binary Translation." *Proceedings of
the 15th ACM SIGPLAN/SIGOPS International Conference on Virtual
Execution Environments (VEE '19)*, Providence, 14 April 2019.
<https://doi.org/10.1145/3313808.3313811>

### `ErtlGregg2003`

M. Anton Ertl and David Gregg. "The Structure and Performance of
Efficient Interpreters." *Journal of Instruction-Level Parallelism* 5,
pages 1-25, 2003.

### `Feng2026`

Kai Feng, Huanting Wang, Jeremy Singer, and Zheng Wang. "Interpreter
Memory Safety via Differential Fuzzing with a CHERI on Top."
*Proceedings of the 2026 ACM SIGPLAN International Symposium on Memory
Management (ISMM '26)*, Boulder, 16 June 2026.
<https://doi.org/10.1145/3814942.3816133>

### `FlanaganFreund2009`

Cormac Flanagan and Stephen N. Freund. "FastTrack: Efficient and
Precise Dynamic Race Detection." *PLDI '09*, 2009.

Copy: the authors' revision of 1 July 2016.

### `FlanaganGodefroid2005`

Cormac Flanagan and Patrice Godefroid. "Dynamic Partial-Order Reduction
for Model Checking Software." *POPL '05*, Long Beach, January 2005.

### `Fujimoto1990`

Richard M. Fujimoto. "Parallel Discrete Event Simulation."
*Communications of the ACM* 33(10), October 1990.

### `Godefroid1996`

Patrice Godefroid. "Partial-Order Methods for the Verification of
Concurrent Systems: An Approach to the State-Explosion Problem."
Doctoral thesis, Université de Liège, Faculté des Sciences Appliquées,
academic year 1994-1995.

Copy: the thesis. The key's year (1996) is not the year the thesis
prints.

### `JiaHarman2011`

Yue Jia and Mark Harman. "An Analysis and Survey of the Development of
Mutation Testing." *IEEE Transactions on Software Engineering*.
<https://doi.org/10.1109/TSE.2010.62>

Copy: accepted version before final editing, copyright 2010. It prints
no volume.

### `Jiang2022`

Muhui Jiang, Tianyi Xu, Yajin Zhou, and others. "Examiner:
Automatically Locating Inconsistent Instructions between Real Devices
and CPU Emulators for ARM." *ASPLOS '22*, Lausanne, February-March
2022. <https://doi.org/10.1145/3503222.3507736>

### `Kistler2006`

Michael Kistler, Michael Perrone, and Fabrizio Petrini. "Cell
Multiprocessor Communication Network: Built for Speed." *IEEE Micro*,
May-June 2006.

### `Klees2018`

George Klees, Andrew Ruef, Benji Cooper, Shiyi Wei, and Michael Hicks.
"Evaluating Fuzz Testing." *2018 ACM SIGSAC Conference on Computer and
Communications Security (CCS '18)*, Toronto, October 2018.
<https://doi.org/10.1145/3243734.3243804>

### `Kokologiannakis2022`

Michalis Kokologiannakis, Iason Marmanis, Vladimir Gladstein, and
Viktor Vafeiadis. "Truly Stateless, Optimal Dynamic Partial Order
Reduction." *Proceedings of the ACM on Programming Languages* 6, POPL,
Article 49, January 2022. <https://doi.org/10.1145/3498711>

### `Kokologiannakis2024`

Michalis Kokologiannakis, Rupak Majumdar, and Viktor Vafeiadis.
"Enhancing GenMC's Usability and Performance." 2024 (the key's year).

Copy: author version. It prints no venue and no year.

### `Krook2023`

Robert Krook, Nicholas Smallbone, Bo Joel Svensson, and Koen Claessen.
"QuickerCheck: Implementing and Evaluating a Parallel Run-Time for
QuickCheck." *IFL 2023*, Braga, August 2023.
<https://doi.org/10.1145/3652561.3652570>

### `Lamport1978`

Leslie Lamport. "Time, Clocks, and the Ordering of Events in a
Distributed System." *Communications of the ACM* 21(7), July 1978.

### `Le2014`

Vu Le, Mehrdad Afshari, and Zhendong Su. "Compiler Validation via
Equivalence Modulo Inputs." *PLDI '14*, 2014.
<https://doi.org/10.1145/2594291.2594334>

### `LemireKaser2014`

Daniel Lemire and Owen Kaser. "Strongly universal string hashing is
fast." <https://arxiv.org/abs/1202.4961v6>

Copy: arXiv:1202.4961v6, 20 September 2018. The key's year (2014) is
not printed in it.

### `Lewi2019`

Kevin Lewi, Wonho Kim, Ilya Maykov, and Stephen Weis. "Securing Update
Propagation with Homomorphic Hashing." Facebook. 2019 (the key's year).

Copy: it prints no venue and no year.

### `Liew2017`

Daniel Liew, Daniel Schemmel, Cristian Cadar, Alastair F. Donaldson,
Rafael Zähl, and Klaus Wehrle. "Floating-Point Symbolic Execution: A
Case Study in N-Version Programming." *ASE 2017*, 2017.

Copy: accepted version.

### `Liu2024`

Zhengyang Liu, Stefan Mada, and John Regehr. "Minotaur: A SIMD-Oriented
Synthesizing Superoptimizer." *Proceedings of the ACM on Programming
Languages* 8, OOPSLA2, Article 326, October 2024.
<https://doi.org/10.1145/3689766>

### `Lopes2021`

Nuno P. Lopes, Juneyoung Lee, Chung-Kil Hur, Zhengyang Liu, and John
Regehr. "Alive2: Bounded Translation Validation for LLVM." *PLDI '21*,
June 2021. <https://doi.org/10.1145/3453483.3454030>

### `Lubachevsky1989`

Boris D. Lubachevsky. "Efficient Distributed Event-Driven Simulations
of Multiple-Loop Networks." *Communications of the ACM* 32(1), January
1989.

### `Manes2021`

Valentin J. M. Manès, HyungSeok Han, Choongwoo Han, Sang Kil Cha,
Manuel Egele, Edward J. Schwartz, and Maverick Woo. "The Art, Science,
and Engineering of Fuzzing: A Survey."

Copy: manuscript submitted 8 April 2019 and revised 18 September 2019.
It prints no venue. The key's year (2021) is not printed in it.

### `Martignoni2009`

Lorenzo Martignoni, Roberto Paleari, Giampaolo Fresi Roglia, and
Danilo Bruschi. "Testing CPU Emulators." *ISSTA '09*, Chicago, July
2009. ISBN 978-1-60558-338-9.

### `Martignoni2012`

Lorenzo Martignoni, Stephen McCamant, Pongsin Poosankam, Dawn Song, and
Petros Maniatis. "Path-Exploration Lifting: Hi-Fi Tests for Lo-Fi
Emulators." *ASPLOS '12*, London, March 2012.

### `Mazurkiewicz1977`

Antoni Mazurkiewicz. "Concurrent Program Schemes and Their
Interpretations." Datalogisk Afdeling, Aarhus Universitet, 1977.

Copy: draft for the Aarhus Workshop on Verification of Parallel
Processes, June 1977.

### `McKeeman1998`

William M. McKeeman. "Differential Testing for Software." *Digital
Technical Journal* 10(1), pages 100-107, 1998.

### `Menendez2016`

David Menendez, Santosh Nagarakatte, and Aarti Gupta. "Alive-FP:
Automated Verification of Floating Point Based Peephole Optimizations
in LLVM." 2016 (the key's year).

Copy: it prints no venue and no year.

### `Monniaux2008`

David Monniaux. "The pitfalls of verifying floating-point
computations." <https://arxiv.org/abs/cs/0701192v5>

Copy: arXiv:cs/0701192v5, 22 May 2008.

### `Mueller2005`

Silvia M. Mueller, Christian Jacobi, Hwa-Joon Oh, Kevin D. Tran, Scott
R. Cottier, Brad W. Michael, and others. "The Vector Floating-Point
Unit in a Synergistic Processor Element of a CELL Processor." IBM. 2005
(the key's year).

Copy: it prints no venue and no year.

### `Mukherjee2024`

Manasij Mukherjee and John Regehr. "Hydra: Generalizing Peephole
Optimizations with Program Synthesis." *Proceedings of the ACM on
Programming Languages* 8, OOPSLA1, Article 120, April 2024.
<https://doi.org/10.1145/3649837>

### `Mullen2016`

Eric Mullen, Daryl Zuniga, Zachary Tatlock, and Dan Grossman. "Verified
Peephole Optimizations for CompCert." 2016 (the key's year).

Copy: author version. Its venue and DOI fields are placeholders.

### `Necula2000`

George C. Necula. "Translation Validation for an Optimizing Compiler."
*Proceedings of the ACM SIGPLAN Conference on Programming Language
Design and Implementation*, Vancouver, pages 83-95, 2000.

### `Nguyen2018`

Huyen T. T. Nguyen, César Rodríguez, Marcelo Sousa, Camille Coti, and
Laure Petrucci. "Quasi-Optimal Partial Order Reduction."
<https://arxiv.org/abs/1802.03950v3>

Copy: extended version of the CAV '18 paper, arXiv:1802.03950v3, 20
April 2018.

### `Olszewski2009`

Marek Olszewski, Jason Ansel, and Saman Amarasinghe. "Kendo: Efficient
Deterministic Multithreading in Software." *ASPLOS '09*, March 2009.
ISBN 978-1-60558-215-3.

### `Padhye2019`

Rohan Padhye, Caroline Lemieux, Koushik Sen, Mike Papadakis, and Yves
Le Traon. "Semantic Fuzzing with Zest." *ISSTA '19*, Beijing, July
2019. <https://doi.org/10.1145/3293882.3330576>

### `Petsios2017`

Theofilos Petsios, Adrian Tang, Salvatore Stolfo, Angelos D. Keromytis,
and Suman Jana. "NEZHA: Efficient Domain-Independent Differential
Testing." 2017 (the key's year).

Copy: it prints no venue and no year.

### `Regehr2012`

John Regehr, Yang Chen, Pascal Cuoq, Eric Eide, Chucky Ellison, and
Xuejun Yang. "Test-Case Reduction for C Compiler Bugs." *Proceedings of
the 2012 ACM SIGPLAN Conference on Programming Language Design and
Implementation (PLDI)*, Beijing, June 2012.

Copy: author version.

### `Rodriguez2015`

César Rodríguez, Marcelo Sousa, Subodh Sharma, and Daniel Kroening.
"Unfolding-based Partial Order Reduction."
<https://arxiv.org/abs/1507.00980v1>

Copy: long version of the CONCUR 2015 paper, arXiv:1507.00980v1, 3 July
2015.

### `Schkufza2013`

Eric Schkufza, Rahul Sharma, and Alex Aiken. "Stochastic
Superoptimization." *ASPLOS '13*, Houston, March 2013. ISBN
978-1-4503-1870-9.

### `Schkufza2014`

Eric Schkufza, Rahul Sharma, and Alex Aiken. "Stochastic Optimization
of Floating-Point Programs with Tunable Precision." *PLDI '14*, 2014.
<https://doi.org/10.1145/2594291.2594302>

### `ValmariHansen2016`

Antti Valmari and Henri Hansen. "Stubborn Set Intuition Explained."
*PNSE '16: Petri Nets and Software Engineering*, 2016.

### `Veggalam2016`

Spandan Veggalam, Sanjay Rawat, Istvan Haller, and Herbert Bos.
"IFuzzer: An Evolutionary Interpreter Fuzzer using Genetic
Programming." *ESORICS '16*, 2016.
<https://doi.org/10.1007/978-3-319-45744-4_29>

Copy: author version.

### `Verdonk2001Basic`

Brigitte Verdonk, Annie Cuyt, and Dennis Verschaeren. "A Precision- and
Range-Independent Tool for Testing Floating-Point Arithmetic I: Basic
Operations, Square Root, and Remainder." *ACM Transactions on
Mathematical Software* 27(1), pages 92-118, March 2001.

### `Verdonk2001Conversions`

Brigitte Verdonk, Annie Cuyt, and Dennis Verschaeren. "A Precision- and
Range-Independent Tool for Testing Floating-Point Arithmetic II:
Conversions." *ACM Transactions on Mathematical Software* 27(1), pages
119-140, March 2001.

### `Wang2024`

Qian Wang and Ralf Jung. "Rustlantis: Randomized Differential Testing
of the Rust Compiler." *Proceedings of the ACM on Programming
Languages* 8, OOPSLA2, Article 340, October 2024.
<https://doi.org/10.1145/3689780>

### `Watt2023`

Conrad Watt, Maja Trela, Peter Lammich, and Florian Märkl.
"WasmRef-Isabelle: A Verified Monadic Interpreter and Industrial
Fuzzing Oracle for WebAssembly." *Proceedings of the ACM on Programming
Languages* 7, PLDI, Article 110, June 2023.
<https://doi.org/10.1145/3591224>

### `WegmanCarter1981`

Mark N. Wegman and J. Lawrence Carter. "New Hash Functions and Their
Use in Authentication and Set Equality." *Journal of Computer and
System Sciences* 22, pages 265-279, 1981.

### `Yang2011`

Xuejun Yang, Yang Chen, Eric Eide, and John Regehr. "Finding and
Understanding Bugs in C Compilers." *Proceedings of the 2011 ACM
SIGPLAN Conference on Programming Language Design and Implementation
(PLDI)*, San Jose, June 2011.

Copy: author version.
