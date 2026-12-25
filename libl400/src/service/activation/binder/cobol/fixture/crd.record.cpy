*> Full service signature + existing L400TXT1 draft record.
01 CRD-FRAME.
   05 CRD-CONTRACT PIC X(179).
*> Generated L400TXT1 record, free format; do not add padding.
   05 CRD-RECORD.
   10 CRD-SCHEMA PIC X(41).
   10 CRD-F-RESULT-LEN-LE.
   15 CRD-F-RESULT-LEN-LO PIC X.
   15 CRD-F-RESULT-LEN-HI PIC X.
   10 CRD-F-RESULT-TEXT PIC X(34).
