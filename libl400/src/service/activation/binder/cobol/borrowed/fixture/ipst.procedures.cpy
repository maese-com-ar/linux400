*> Generated paragraphs; main flow must return before this COPY.
IPST-CHECK.
    MOVE 0 TO IPST-STATUS
    IF IPST-SCHEMA NOT = IPST-EXPECTED-SCHEMA
        MOVE 5 TO IPST-STATUS
    END-IF.
IPST-INIT.
    MOVE LOW-VALUES TO IPST-RECORD
    MOVE IPST-EXPECTED-SCHEMA TO IPST-SCHEMA
    MOVE 0 TO IPST-STATUS IPST-LENGTH
    MOVE LOW-VALUES TO IPST-VALUE.
IPST-GET-P0.
    PERFORM IPST-CHECK
    IF IPST-STATUS = 0
        COMPUTE IPST-LENGTH =
            FUNCTION ORD(IPST-F-P0-LEN-LO) - 1 +
            256 * (FUNCTION ORD(IPST-F-P0-LEN-HI) - 1)
        END-COMPUTE
        IF IPST-LENGTH > IPST-F-P0-WIDTH
            MOVE 5 TO IPST-STATUS
        ELSE
            PERFORM VARYING IPST-INDEX FROM 1 BY 1
                UNTIL IPST-INDEX > IPST-F-P0-WIDTH
                    OR IPST-STATUS NOT = 0
                COMPUTE IPST-OCTET =
                    FUNCTION ORD(IPST-F-P0-TEXT(IPST-INDEX:1)) - 1
                END-COMPUTE
                IF IPST-INDEX <= IPST-LENGTH
                    IF IPST-OCTET < 32 OR IPST-OCTET > 126
                        MOVE 5 TO IPST-STATUS
                    END-IF
                ELSE
                    IF IPST-OCTET NOT = 0
                        MOVE 5 TO IPST-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF IPST-STATUS = 0
                MOVE LOW-VALUES TO IPST-VALUE
                IF IPST-LENGTH > 0
                    MOVE IPST-F-P0-TEXT(1:IPST-LENGTH)
                        TO IPST-VALUE(1:IPST-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
IPST-SET-P0.
    PERFORM IPST-CHECK
    IF IPST-STATUS = 0
        IF IPST-LENGTH > IPST-F-P0-WIDTH
            MOVE 4 TO IPST-STATUS
        ELSE
            PERFORM VARYING IPST-INDEX FROM 1 BY 1
                UNTIL IPST-INDEX > IPST-LENGTH
                    OR IPST-STATUS NOT = 0
                COMPUTE IPST-OCTET =
                    FUNCTION ORD(IPST-VALUE(IPST-INDEX:1)) - 1
                END-COMPUTE
                IF IPST-OCTET < 32 OR IPST-OCTET > 126
                    MOVE 5 TO IPST-STATUS
                END-IF
            END-PERFORM
            IF IPST-STATUS = 0
                MOVE LOW-VALUES TO IPST-F-P0-TEXT
                IF IPST-LENGTH > 0
                    MOVE IPST-VALUE(1:IPST-LENGTH)
                        TO IPST-F-P0-TEXT(1:IPST-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(IPST-LENGTH, 256) + 1)
                    TO IPST-F-P0-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(IPST-LENGTH / 256) + 1)
                    TO IPST-F-P0-LEN-HI
            END-IF
        END-IF
    END-IF.
IPST-GET-P1.
    PERFORM IPST-CHECK
    IF IPST-STATUS = 0
        COMPUTE IPST-LENGTH =
            FUNCTION ORD(IPST-F-P1-LEN-LO) - 1 +
            256 * (FUNCTION ORD(IPST-F-P1-LEN-HI) - 1)
        END-COMPUTE
        IF IPST-LENGTH > IPST-F-P1-WIDTH
            MOVE 5 TO IPST-STATUS
        ELSE
            PERFORM VARYING IPST-INDEX FROM 1 BY 1
                UNTIL IPST-INDEX > IPST-F-P1-WIDTH
                    OR IPST-STATUS NOT = 0
                COMPUTE IPST-OCTET =
                    FUNCTION ORD(IPST-F-P1-TEXT(IPST-INDEX:1)) - 1
                END-COMPUTE
                IF IPST-INDEX <= IPST-LENGTH
                    IF IPST-OCTET < 32 OR IPST-OCTET > 126
                        MOVE 5 TO IPST-STATUS
                    END-IF
                ELSE
                    IF IPST-OCTET NOT = 0
                        MOVE 5 TO IPST-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF IPST-STATUS = 0
                MOVE LOW-VALUES TO IPST-VALUE
                IF IPST-LENGTH > 0
                    MOVE IPST-F-P1-TEXT(1:IPST-LENGTH)
                        TO IPST-VALUE(1:IPST-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
IPST-SET-P1.
    PERFORM IPST-CHECK
    IF IPST-STATUS = 0
        IF IPST-LENGTH > IPST-F-P1-WIDTH
            MOVE 4 TO IPST-STATUS
        ELSE
            PERFORM VARYING IPST-INDEX FROM 1 BY 1
                UNTIL IPST-INDEX > IPST-LENGTH
                    OR IPST-STATUS NOT = 0
                COMPUTE IPST-OCTET =
                    FUNCTION ORD(IPST-VALUE(IPST-INDEX:1)) - 1
                END-COMPUTE
                IF IPST-OCTET < 32 OR IPST-OCTET > 126
                    MOVE 5 TO IPST-STATUS
                END-IF
            END-PERFORM
            IF IPST-STATUS = 0
                MOVE LOW-VALUES TO IPST-F-P1-TEXT
                IF IPST-LENGTH > 0
                    MOVE IPST-VALUE(1:IPST-LENGTH)
                        TO IPST-F-P1-TEXT(1:IPST-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(IPST-LENGTH, 256) + 1)
                    TO IPST-F-P1-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(IPST-LENGTH / 256) + 1)
                    TO IPST-F-P1-LEN-HI
            END-IF
        END-IF
    END-IF.
IPST-GET-P2.
    PERFORM IPST-CHECK
    IF IPST-STATUS = 0
        COMPUTE IPST-LENGTH =
            FUNCTION ORD(IPST-F-P2-LEN-LO) - 1 +
            256 * (FUNCTION ORD(IPST-F-P2-LEN-HI) - 1)
        END-COMPUTE
        IF IPST-LENGTH > IPST-F-P2-WIDTH
            MOVE 5 TO IPST-STATUS
        ELSE
            PERFORM VARYING IPST-INDEX FROM 1 BY 1
                UNTIL IPST-INDEX > IPST-F-P2-WIDTH
                    OR IPST-STATUS NOT = 0
                COMPUTE IPST-OCTET =
                    FUNCTION ORD(IPST-F-P2-TEXT(IPST-INDEX:1)) - 1
                END-COMPUTE
                IF IPST-INDEX <= IPST-LENGTH
                    IF IPST-OCTET < 32 OR IPST-OCTET > 126
                        MOVE 5 TO IPST-STATUS
                    END-IF
                ELSE
                    IF IPST-OCTET NOT = 0
                        MOVE 5 TO IPST-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF IPST-STATUS = 0
                MOVE LOW-VALUES TO IPST-VALUE
                IF IPST-LENGTH > 0
                    MOVE IPST-F-P2-TEXT(1:IPST-LENGTH)
                        TO IPST-VALUE(1:IPST-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
IPST-SET-P2.
    PERFORM IPST-CHECK
    IF IPST-STATUS = 0
        IF IPST-LENGTH > IPST-F-P2-WIDTH
            MOVE 4 TO IPST-STATUS
        ELSE
            PERFORM VARYING IPST-INDEX FROM 1 BY 1
                UNTIL IPST-INDEX > IPST-LENGTH
                    OR IPST-STATUS NOT = 0
                COMPUTE IPST-OCTET =
                    FUNCTION ORD(IPST-VALUE(IPST-INDEX:1)) - 1
                END-COMPUTE
                IF IPST-OCTET < 32 OR IPST-OCTET > 126
                    MOVE 5 TO IPST-STATUS
                END-IF
            END-PERFORM
            IF IPST-STATUS = 0
                MOVE LOW-VALUES TO IPST-F-P2-TEXT
                IF IPST-LENGTH > 0
                    MOVE IPST-VALUE(1:IPST-LENGTH)
                        TO IPST-F-P2-TEXT(1:IPST-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(IPST-LENGTH, 256) + 1)
                    TO IPST-F-P2-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(IPST-LENGTH / 256) + 1)
                    TO IPST-F-P2-LEN-HI
            END-IF
        END-IF
    END-IF.
IPST-GET-P3.
    PERFORM IPST-CHECK
    IF IPST-STATUS = 0
        COMPUTE IPST-LENGTH =
            FUNCTION ORD(IPST-F-P3-LEN-LO) - 1 +
            256 * (FUNCTION ORD(IPST-F-P3-LEN-HI) - 1)
        END-COMPUTE
        IF IPST-LENGTH > IPST-F-P3-WIDTH
            MOVE 5 TO IPST-STATUS
        ELSE
            PERFORM VARYING IPST-INDEX FROM 1 BY 1
                UNTIL IPST-INDEX > IPST-F-P3-WIDTH
                    OR IPST-STATUS NOT = 0
                COMPUTE IPST-OCTET =
                    FUNCTION ORD(IPST-F-P3-TEXT(IPST-INDEX:1)) - 1
                END-COMPUTE
                IF IPST-INDEX <= IPST-LENGTH
                    IF IPST-OCTET < 32 OR IPST-OCTET > 126
                        MOVE 5 TO IPST-STATUS
                    END-IF
                ELSE
                    IF IPST-OCTET NOT = 0
                        MOVE 5 TO IPST-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF IPST-STATUS = 0
                MOVE LOW-VALUES TO IPST-VALUE
                IF IPST-LENGTH > 0
                    MOVE IPST-F-P3-TEXT(1:IPST-LENGTH)
                        TO IPST-VALUE(1:IPST-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
IPST-SET-P3.
    PERFORM IPST-CHECK
    IF IPST-STATUS = 0
        IF IPST-LENGTH > IPST-F-P3-WIDTH
            MOVE 4 TO IPST-STATUS
        ELSE
            PERFORM VARYING IPST-INDEX FROM 1 BY 1
                UNTIL IPST-INDEX > IPST-LENGTH
                    OR IPST-STATUS NOT = 0
                COMPUTE IPST-OCTET =
                    FUNCTION ORD(IPST-VALUE(IPST-INDEX:1)) - 1
                END-COMPUTE
                IF IPST-OCTET < 32 OR IPST-OCTET > 126
                    MOVE 5 TO IPST-STATUS
                END-IF
            END-PERFORM
            IF IPST-STATUS = 0
                MOVE LOW-VALUES TO IPST-F-P3-TEXT
                IF IPST-LENGTH > 0
                    MOVE IPST-VALUE(1:IPST-LENGTH)
                        TO IPST-F-P3-TEXT(1:IPST-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(IPST-LENGTH, 256) + 1)
                    TO IPST-F-P3-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(IPST-LENGTH / 256) + 1)
                    TO IPST-F-P3-LEN-HI
            END-IF
        END-IF
    END-IF.
IPST-GET-RESULT.
    PERFORM IPST-CHECK
    IF IPST-STATUS = 0
        COMPUTE IPST-LENGTH =
            FUNCTION ORD(IPST-F-RESULT-LEN-LO) - 1 +
            256 * (FUNCTION ORD(IPST-F-RESULT-LEN-HI) - 1)
        END-COMPUTE
        IF IPST-LENGTH > IPST-F-RESULT-WIDTH
            MOVE 5 TO IPST-STATUS
        ELSE
            PERFORM VARYING IPST-INDEX FROM 1 BY 1
                UNTIL IPST-INDEX > IPST-F-RESULT-WIDTH
                    OR IPST-STATUS NOT = 0
                COMPUTE IPST-OCTET =
                    FUNCTION ORD(IPST-F-RESULT-TEXT(IPST-INDEX:1)) - 1
                END-COMPUTE
                IF IPST-INDEX <= IPST-LENGTH
                    IF IPST-OCTET < 32 OR IPST-OCTET > 126
                        MOVE 5 TO IPST-STATUS
                    END-IF
                ELSE
                    IF IPST-OCTET NOT = 0
                        MOVE 5 TO IPST-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF IPST-STATUS = 0
                MOVE LOW-VALUES TO IPST-VALUE
                IF IPST-LENGTH > 0
                    MOVE IPST-F-RESULT-TEXT(1:IPST-LENGTH)
                        TO IPST-VALUE(1:IPST-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
IPST-SET-RESULT.
    PERFORM IPST-CHECK
    IF IPST-STATUS = 0
        IF IPST-LENGTH > IPST-F-RESULT-WIDTH
            MOVE 4 TO IPST-STATUS
        ELSE
            PERFORM VARYING IPST-INDEX FROM 1 BY 1
                UNTIL IPST-INDEX > IPST-LENGTH
                    OR IPST-STATUS NOT = 0
                COMPUTE IPST-OCTET =
                    FUNCTION ORD(IPST-VALUE(IPST-INDEX:1)) - 1
                END-COMPUTE
                IF IPST-OCTET < 32 OR IPST-OCTET > 126
                    MOVE 5 TO IPST-STATUS
                END-IF
            END-PERFORM
            IF IPST-STATUS = 0
                MOVE LOW-VALUES TO IPST-F-RESULT-TEXT
                IF IPST-LENGTH > 0
                    MOVE IPST-VALUE(1:IPST-LENGTH)
                        TO IPST-F-RESULT-TEXT(1:IPST-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(IPST-LENGTH, 256) + 1)
                    TO IPST-F-RESULT-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(IPST-LENGTH / 256) + 1)
                    TO IPST-F-RESULT-LEN-HI
            END-IF
        END-IF
    END-IF.

IPST-FRAME-INIT.
    MOVE IPST-EXPECTED-CONTRACT TO IPST-CONTRACT
    PERFORM IPST-INIT.
IPST-CALL.
    CALL STATIC "l400_service_cobol_borrowed_call_v1"
        USING BY REFERENCE IPST-HOST IPST-IMPORT-ALIAS
            IPST-ALIAS-LENGTH IPST-FRAME IPST-FRAME-LENGTH
        RETURNING IPST-STATUS
    END-CALL.
