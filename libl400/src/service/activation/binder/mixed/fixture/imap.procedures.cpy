*> Generated paragraphs; main flow must return before this COPY.
IMAP-CHECK.
    MOVE 0 TO IMAP-STATUS
    IF IMAP-SCHEMA NOT = IMAP-EXPECTED-SCHEMA
        MOVE 5 TO IMAP-STATUS
    END-IF.
IMAP-INIT.
    MOVE LOW-VALUES TO IMAP-RECORD
    MOVE IMAP-EXPECTED-SCHEMA TO IMAP-SCHEMA
    MOVE 0 TO IMAP-STATUS IMAP-LENGTH
    MOVE LOW-VALUES TO IMAP-VALUE.
IMAP-GET-P0.
    PERFORM IMAP-CHECK
    IF IMAP-STATUS = 0
        COMPUTE IMAP-LENGTH =
            FUNCTION ORD(IMAP-F-P0-LEN-LO) - 1 +
            256 * (FUNCTION ORD(IMAP-F-P0-LEN-HI) - 1)
        END-COMPUTE
        IF IMAP-LENGTH > IMAP-F-P0-WIDTH
            MOVE 5 TO IMAP-STATUS
        ELSE
            PERFORM VARYING IMAP-INDEX FROM 1 BY 1
                UNTIL IMAP-INDEX > IMAP-F-P0-WIDTH
                    OR IMAP-STATUS NOT = 0
                COMPUTE IMAP-OCTET =
                    FUNCTION ORD(IMAP-F-P0-TEXT(IMAP-INDEX:1)) - 1
                END-COMPUTE
                IF IMAP-INDEX <= IMAP-LENGTH
                    IF IMAP-OCTET < 32 OR IMAP-OCTET > 126
                        MOVE 5 TO IMAP-STATUS
                    END-IF
                ELSE
                    IF IMAP-OCTET NOT = 0
                        MOVE 5 TO IMAP-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF IMAP-STATUS = 0
                MOVE LOW-VALUES TO IMAP-VALUE
                IF IMAP-LENGTH > 0
                    MOVE IMAP-F-P0-TEXT(1:IMAP-LENGTH)
                        TO IMAP-VALUE(1:IMAP-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
IMAP-SET-P0.
    PERFORM IMAP-CHECK
    IF IMAP-STATUS = 0
        IF IMAP-LENGTH > IMAP-F-P0-WIDTH
            MOVE 4 TO IMAP-STATUS
        ELSE
            PERFORM VARYING IMAP-INDEX FROM 1 BY 1
                UNTIL IMAP-INDEX > IMAP-LENGTH
                    OR IMAP-STATUS NOT = 0
                COMPUTE IMAP-OCTET =
                    FUNCTION ORD(IMAP-VALUE(IMAP-INDEX:1)) - 1
                END-COMPUTE
                IF IMAP-OCTET < 32 OR IMAP-OCTET > 126
                    MOVE 5 TO IMAP-STATUS
                END-IF
            END-PERFORM
            IF IMAP-STATUS = 0
                MOVE LOW-VALUES TO IMAP-F-P0-TEXT
                IF IMAP-LENGTH > 0
                    MOVE IMAP-VALUE(1:IMAP-LENGTH)
                        TO IMAP-F-P0-TEXT(1:IMAP-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(IMAP-LENGTH, 256) + 1)
                    TO IMAP-F-P0-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(IMAP-LENGTH / 256) + 1)
                    TO IMAP-F-P0-LEN-HI
            END-IF
        END-IF
    END-IF.
IMAP-GET-P1.
    PERFORM IMAP-CHECK
    IF IMAP-STATUS = 0
        COMPUTE IMAP-LENGTH =
            FUNCTION ORD(IMAP-F-P1-LEN-LO) - 1 +
            256 * (FUNCTION ORD(IMAP-F-P1-LEN-HI) - 1)
        END-COMPUTE
        IF IMAP-LENGTH > IMAP-F-P1-WIDTH
            MOVE 5 TO IMAP-STATUS
        ELSE
            PERFORM VARYING IMAP-INDEX FROM 1 BY 1
                UNTIL IMAP-INDEX > IMAP-F-P1-WIDTH
                    OR IMAP-STATUS NOT = 0
                COMPUTE IMAP-OCTET =
                    FUNCTION ORD(IMAP-F-P1-TEXT(IMAP-INDEX:1)) - 1
                END-COMPUTE
                IF IMAP-INDEX <= IMAP-LENGTH
                    IF IMAP-OCTET < 32 OR IMAP-OCTET > 126
                        MOVE 5 TO IMAP-STATUS
                    END-IF
                ELSE
                    IF IMAP-OCTET NOT = 0
                        MOVE 5 TO IMAP-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF IMAP-STATUS = 0
                MOVE LOW-VALUES TO IMAP-VALUE
                IF IMAP-LENGTH > 0
                    MOVE IMAP-F-P1-TEXT(1:IMAP-LENGTH)
                        TO IMAP-VALUE(1:IMAP-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
IMAP-SET-P1.
    PERFORM IMAP-CHECK
    IF IMAP-STATUS = 0
        IF IMAP-LENGTH > IMAP-F-P1-WIDTH
            MOVE 4 TO IMAP-STATUS
        ELSE
            PERFORM VARYING IMAP-INDEX FROM 1 BY 1
                UNTIL IMAP-INDEX > IMAP-LENGTH
                    OR IMAP-STATUS NOT = 0
                COMPUTE IMAP-OCTET =
                    FUNCTION ORD(IMAP-VALUE(IMAP-INDEX:1)) - 1
                END-COMPUTE
                IF IMAP-OCTET < 32 OR IMAP-OCTET > 126
                    MOVE 5 TO IMAP-STATUS
                END-IF
            END-PERFORM
            IF IMAP-STATUS = 0
                MOVE LOW-VALUES TO IMAP-F-P1-TEXT
                IF IMAP-LENGTH > 0
                    MOVE IMAP-VALUE(1:IMAP-LENGTH)
                        TO IMAP-F-P1-TEXT(1:IMAP-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(IMAP-LENGTH, 256) + 1)
                    TO IMAP-F-P1-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(IMAP-LENGTH / 256) + 1)
                    TO IMAP-F-P1-LEN-HI
            END-IF
        END-IF
    END-IF.
IMAP-GET-P2.
    PERFORM IMAP-CHECK
    IF IMAP-STATUS = 0
        COMPUTE IMAP-LENGTH =
            FUNCTION ORD(IMAP-F-P2-LEN-LO) - 1 +
            256 * (FUNCTION ORD(IMAP-F-P2-LEN-HI) - 1)
        END-COMPUTE
        IF IMAP-LENGTH > IMAP-F-P2-WIDTH
            MOVE 5 TO IMAP-STATUS
        ELSE
            PERFORM VARYING IMAP-INDEX FROM 1 BY 1
                UNTIL IMAP-INDEX > IMAP-F-P2-WIDTH
                    OR IMAP-STATUS NOT = 0
                COMPUTE IMAP-OCTET =
                    FUNCTION ORD(IMAP-F-P2-TEXT(IMAP-INDEX:1)) - 1
                END-COMPUTE
                IF IMAP-INDEX <= IMAP-LENGTH
                    IF IMAP-OCTET < 32 OR IMAP-OCTET > 126
                        MOVE 5 TO IMAP-STATUS
                    END-IF
                ELSE
                    IF IMAP-OCTET NOT = 0
                        MOVE 5 TO IMAP-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF IMAP-STATUS = 0
                MOVE LOW-VALUES TO IMAP-VALUE
                IF IMAP-LENGTH > 0
                    MOVE IMAP-F-P2-TEXT(1:IMAP-LENGTH)
                        TO IMAP-VALUE(1:IMAP-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
IMAP-SET-P2.
    PERFORM IMAP-CHECK
    IF IMAP-STATUS = 0
        IF IMAP-LENGTH > IMAP-F-P2-WIDTH
            MOVE 4 TO IMAP-STATUS
        ELSE
            PERFORM VARYING IMAP-INDEX FROM 1 BY 1
                UNTIL IMAP-INDEX > IMAP-LENGTH
                    OR IMAP-STATUS NOT = 0
                COMPUTE IMAP-OCTET =
                    FUNCTION ORD(IMAP-VALUE(IMAP-INDEX:1)) - 1
                END-COMPUTE
                IF IMAP-OCTET < 32 OR IMAP-OCTET > 126
                    MOVE 5 TO IMAP-STATUS
                END-IF
            END-PERFORM
            IF IMAP-STATUS = 0
                MOVE LOW-VALUES TO IMAP-F-P2-TEXT
                IF IMAP-LENGTH > 0
                    MOVE IMAP-VALUE(1:IMAP-LENGTH)
                        TO IMAP-F-P2-TEXT(1:IMAP-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(IMAP-LENGTH, 256) + 1)
                    TO IMAP-F-P2-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(IMAP-LENGTH / 256) + 1)
                    TO IMAP-F-P2-LEN-HI
            END-IF
        END-IF
    END-IF.
IMAP-GET-P3.
    PERFORM IMAP-CHECK
    IF IMAP-STATUS = 0
        COMPUTE IMAP-LENGTH =
            FUNCTION ORD(IMAP-F-P3-LEN-LO) - 1 +
            256 * (FUNCTION ORD(IMAP-F-P3-LEN-HI) - 1)
        END-COMPUTE
        IF IMAP-LENGTH > IMAP-F-P3-WIDTH
            MOVE 5 TO IMAP-STATUS
        ELSE
            PERFORM VARYING IMAP-INDEX FROM 1 BY 1
                UNTIL IMAP-INDEX > IMAP-F-P3-WIDTH
                    OR IMAP-STATUS NOT = 0
                COMPUTE IMAP-OCTET =
                    FUNCTION ORD(IMAP-F-P3-TEXT(IMAP-INDEX:1)) - 1
                END-COMPUTE
                IF IMAP-INDEX <= IMAP-LENGTH
                    IF IMAP-OCTET < 32 OR IMAP-OCTET > 126
                        MOVE 5 TO IMAP-STATUS
                    END-IF
                ELSE
                    IF IMAP-OCTET NOT = 0
                        MOVE 5 TO IMAP-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF IMAP-STATUS = 0
                MOVE LOW-VALUES TO IMAP-VALUE
                IF IMAP-LENGTH > 0
                    MOVE IMAP-F-P3-TEXT(1:IMAP-LENGTH)
                        TO IMAP-VALUE(1:IMAP-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
IMAP-SET-P3.
    PERFORM IMAP-CHECK
    IF IMAP-STATUS = 0
        IF IMAP-LENGTH > IMAP-F-P3-WIDTH
            MOVE 4 TO IMAP-STATUS
        ELSE
            PERFORM VARYING IMAP-INDEX FROM 1 BY 1
                UNTIL IMAP-INDEX > IMAP-LENGTH
                    OR IMAP-STATUS NOT = 0
                COMPUTE IMAP-OCTET =
                    FUNCTION ORD(IMAP-VALUE(IMAP-INDEX:1)) - 1
                END-COMPUTE
                IF IMAP-OCTET < 32 OR IMAP-OCTET > 126
                    MOVE 5 TO IMAP-STATUS
                END-IF
            END-PERFORM
            IF IMAP-STATUS = 0
                MOVE LOW-VALUES TO IMAP-F-P3-TEXT
                IF IMAP-LENGTH > 0
                    MOVE IMAP-VALUE(1:IMAP-LENGTH)
                        TO IMAP-F-P3-TEXT(1:IMAP-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(IMAP-LENGTH, 256) + 1)
                    TO IMAP-F-P3-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(IMAP-LENGTH / 256) + 1)
                    TO IMAP-F-P3-LEN-HI
            END-IF
        END-IF
    END-IF.
IMAP-GET-RESULT.
    PERFORM IMAP-CHECK
    IF IMAP-STATUS = 0
        COMPUTE IMAP-LENGTH =
            FUNCTION ORD(IMAP-F-RESULT-LEN-LO) - 1 +
            256 * (FUNCTION ORD(IMAP-F-RESULT-LEN-HI) - 1)
        END-COMPUTE
        IF IMAP-LENGTH > IMAP-F-RESULT-WIDTH
            MOVE 5 TO IMAP-STATUS
        ELSE
            PERFORM VARYING IMAP-INDEX FROM 1 BY 1
                UNTIL IMAP-INDEX > IMAP-F-RESULT-WIDTH
                    OR IMAP-STATUS NOT = 0
                COMPUTE IMAP-OCTET =
                    FUNCTION ORD(IMAP-F-RESULT-TEXT(IMAP-INDEX:1)) - 1
                END-COMPUTE
                IF IMAP-INDEX <= IMAP-LENGTH
                    IF IMAP-OCTET < 32 OR IMAP-OCTET > 126
                        MOVE 5 TO IMAP-STATUS
                    END-IF
                ELSE
                    IF IMAP-OCTET NOT = 0
                        MOVE 5 TO IMAP-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF IMAP-STATUS = 0
                MOVE LOW-VALUES TO IMAP-VALUE
                IF IMAP-LENGTH > 0
                    MOVE IMAP-F-RESULT-TEXT(1:IMAP-LENGTH)
                        TO IMAP-VALUE(1:IMAP-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
IMAP-SET-RESULT.
    PERFORM IMAP-CHECK
    IF IMAP-STATUS = 0
        IF IMAP-LENGTH > IMAP-F-RESULT-WIDTH
            MOVE 4 TO IMAP-STATUS
        ELSE
            PERFORM VARYING IMAP-INDEX FROM 1 BY 1
                UNTIL IMAP-INDEX > IMAP-LENGTH
                    OR IMAP-STATUS NOT = 0
                COMPUTE IMAP-OCTET =
                    FUNCTION ORD(IMAP-VALUE(IMAP-INDEX:1)) - 1
                END-COMPUTE
                IF IMAP-OCTET < 32 OR IMAP-OCTET > 126
                    MOVE 5 TO IMAP-STATUS
                END-IF
            END-PERFORM
            IF IMAP-STATUS = 0
                MOVE LOW-VALUES TO IMAP-F-RESULT-TEXT
                IF IMAP-LENGTH > 0
                    MOVE IMAP-VALUE(1:IMAP-LENGTH)
                        TO IMAP-F-RESULT-TEXT(1:IMAP-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(IMAP-LENGTH, 256) + 1)
                    TO IMAP-F-RESULT-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(IMAP-LENGTH / 256) + 1)
                    TO IMAP-F-RESULT-LEN-HI
            END-IF
        END-IF
    END-IF.

IMAP-FRAME-INIT.
    MOVE IMAP-EXPECTED-CONTRACT TO IMAP-CONTRACT
    PERFORM IMAP-INIT.
IMAP-CALL.
    CALL STATIC "l400_service_cobol_borrowed_call_v1"
        USING BY REFERENCE IMAP-HOST IMAP-IMPORT-ALIAS
            IMAP-ALIAS-LENGTH IMAP-FRAME IMAP-FRAME-LENGTH
        RETURNING IMAP-STATUS
    END-CALL.
