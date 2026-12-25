*> Full service signature + existing L400TXT1 draft record.
01 BRD-FRAME.
   05 BRD-CONTRACT PIC X(203).
*> Generated L400TXT1 record, free format; do not add padding.
   05 BRD-RECORD.
   10 BRD-SCHEMA PIC X(41).
   10 BRD-F-RESULT-LEN-LE.
   15 BRD-F-RESULT-LEN-LO PIC X.
   15 BRD-F-RESULT-LEN-HI PIC X.
   10 BRD-F-RESULT-TEXT PIC X(34).
01 BRD-HOST USAGE POINTER.
