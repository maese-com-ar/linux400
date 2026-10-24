*> Generated paragraphs; main flow must return before this COPY.
CRD-CHECK.
    MOVE 0 TO CRD-STATUS
    IF CRD-SCHEMA NOT = CRD-EXPECTED-SCHEMA
        MOVE 5 TO CRD-STATUS
    END-IF.
CRD-INIT.
    MOVE LOW-VALUES TO CRD-RECORD
    MOVE CRD-EXPECTED-SCHEMA TO CRD-SCHEMA
    MOVE 0 TO CRD-STATUS CRD-LENGTH
    MOVE LOW-VALUES TO CRD-VALUE.
CRD-GET-RESULT.
    PERFORM CRD-CHECK
    IF CRD-STATUS = 0
        COMPUTE CRD-LENGTH =
            FUNCTION ORD(CRD-F-RESULT-LEN-LO) - 1 +
            256 * (FUNCTION ORD(CRD-F-RESULT-LEN-HI) - 1)
        END-COMPUTE
        IF CRD-LENGTH > CRD-F-RESULT-WIDTH
            MOVE 5 TO CRD-STATUS
        ELSE
            PERFORM VARYING CRD-INDEX FROM 1 BY 1
                UNTIL CRD-INDEX > CRD-F-RESULT-WIDTH
                    OR CRD-STATUS NOT = 0
                COMPUTE CRD-OCTET =
                    FUNCTION ORD(CRD-F-RESULT-TEXT(CRD-INDEX:1)) - 1
                END-COMPUTE
                IF CRD-INDEX <= CRD-LENGTH
                    IF CRD-OCTET < 32 OR CRD-OCTET > 126
                        MOVE 5 TO CRD-STATUS
                    END-IF
                ELSE
                    IF CRD-OCTET NOT = 0
                        MOVE 5 TO CRD-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF CRD-STATUS = 0
                MOVE LOW-VALUES TO CRD-VALUE
                IF CRD-LENGTH > 0
                    MOVE CRD-F-RESULT-TEXT(1:CRD-LENGTH)
                        TO CRD-VALUE(1:CRD-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
CRD-SET-RESULT.
    PERFORM CRD-CHECK
    IF CRD-STATUS = 0
        IF CRD-LENGTH > CRD-F-RESULT-WIDTH
            MOVE 4 TO CRD-STATUS
        ELSE
            PERFORM VARYING CRD-INDEX FROM 1 BY 1
                UNTIL CRD-INDEX > CRD-LENGTH
                    OR CRD-STATUS NOT = 0
                COMPUTE CRD-OCTET =
                    FUNCTION ORD(CRD-VALUE(CRD-INDEX:1)) - 1
                END-COMPUTE
                IF CRD-OCTET < 32 OR CRD-OCTET > 126
                    MOVE 5 TO CRD-STATUS
                END-IF
            END-PERFORM
            IF CRD-STATUS = 0
                MOVE LOW-VALUES TO CRD-F-RESULT-TEXT
                IF CRD-LENGTH > 0
                    MOVE CRD-VALUE(1:CRD-LENGTH)
                        TO CRD-F-RESULT-TEXT(1:CRD-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(CRD-LENGTH, 256) + 1)
                    TO CRD-F-RESULT-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(CRD-LENGTH / 256) + 1)
                    TO CRD-F-RESULT-LEN-HI
            END-IF
        END-IF
    END-IF.

CRD-FRAME-INIT.
    MOVE CRD-EXPECTED-CONTRACT TO CRD-CONTRACT
    PERFORM CRD-INIT.
CRD-CALL.
    CALL STATIC "l400_service_cobol_call_v1"
        USING BY REFERENCE CRD-HOST CRD-FRAME
            CRD-FRAME-LENGTH
        RETURNING CRD-STATUS
    END-CALL.
