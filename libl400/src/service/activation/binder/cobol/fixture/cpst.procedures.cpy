*> Generated paragraphs; main flow must return before this COPY.
CPST-CHECK.
    MOVE 0 TO CPST-STATUS
    IF CPST-SCHEMA NOT = CPST-EXPECTED-SCHEMA
        MOVE 5 TO CPST-STATUS
    END-IF.
CPST-INIT.
    MOVE LOW-VALUES TO CPST-RECORD
    MOVE CPST-EXPECTED-SCHEMA TO CPST-SCHEMA
    MOVE 0 TO CPST-STATUS CPST-LENGTH
    MOVE LOW-VALUES TO CPST-VALUE.
CPST-GET-P0.
    PERFORM CPST-CHECK
    IF CPST-STATUS = 0
        COMPUTE CPST-LENGTH =
            FUNCTION ORD(CPST-F-P0-LEN-LO) - 1 +
            256 * (FUNCTION ORD(CPST-F-P0-LEN-HI) - 1)
        END-COMPUTE
        IF CPST-LENGTH > CPST-F-P0-WIDTH
            MOVE 5 TO CPST-STATUS
        ELSE
            PERFORM VARYING CPST-INDEX FROM 1 BY 1
                UNTIL CPST-INDEX > CPST-F-P0-WIDTH
                    OR CPST-STATUS NOT = 0
                COMPUTE CPST-OCTET =
                    FUNCTION ORD(CPST-F-P0-TEXT(CPST-INDEX:1)) - 1
                END-COMPUTE
                IF CPST-INDEX <= CPST-LENGTH
                    IF CPST-OCTET < 32 OR CPST-OCTET > 126
                        MOVE 5 TO CPST-STATUS
                    END-IF
                ELSE
                    IF CPST-OCTET NOT = 0
                        MOVE 5 TO CPST-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF CPST-STATUS = 0
                MOVE LOW-VALUES TO CPST-VALUE
                IF CPST-LENGTH > 0
                    MOVE CPST-F-P0-TEXT(1:CPST-LENGTH)
                        TO CPST-VALUE(1:CPST-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
CPST-SET-P0.
    PERFORM CPST-CHECK
    IF CPST-STATUS = 0
        IF CPST-LENGTH > CPST-F-P0-WIDTH
            MOVE 4 TO CPST-STATUS
        ELSE
            PERFORM VARYING CPST-INDEX FROM 1 BY 1
                UNTIL CPST-INDEX > CPST-LENGTH
                    OR CPST-STATUS NOT = 0
                COMPUTE CPST-OCTET =
                    FUNCTION ORD(CPST-VALUE(CPST-INDEX:1)) - 1
                END-COMPUTE
                IF CPST-OCTET < 32 OR CPST-OCTET > 126
                    MOVE 5 TO CPST-STATUS
                END-IF
            END-PERFORM
            IF CPST-STATUS = 0
                MOVE LOW-VALUES TO CPST-F-P0-TEXT
                IF CPST-LENGTH > 0
                    MOVE CPST-VALUE(1:CPST-LENGTH)
                        TO CPST-F-P0-TEXT(1:CPST-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(CPST-LENGTH, 256) + 1)
                    TO CPST-F-P0-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(CPST-LENGTH / 256) + 1)
                    TO CPST-F-P0-LEN-HI
            END-IF
        END-IF
    END-IF.
CPST-GET-P1.
    PERFORM CPST-CHECK
    IF CPST-STATUS = 0
        COMPUTE CPST-LENGTH =
            FUNCTION ORD(CPST-F-P1-LEN-LO) - 1 +
            256 * (FUNCTION ORD(CPST-F-P1-LEN-HI) - 1)
        END-COMPUTE
        IF CPST-LENGTH > CPST-F-P1-WIDTH
            MOVE 5 TO CPST-STATUS
        ELSE
            PERFORM VARYING CPST-INDEX FROM 1 BY 1
                UNTIL CPST-INDEX > CPST-F-P1-WIDTH
                    OR CPST-STATUS NOT = 0
                COMPUTE CPST-OCTET =
                    FUNCTION ORD(CPST-F-P1-TEXT(CPST-INDEX:1)) - 1
                END-COMPUTE
                IF CPST-INDEX <= CPST-LENGTH
                    IF CPST-OCTET < 32 OR CPST-OCTET > 126
                        MOVE 5 TO CPST-STATUS
                    END-IF
                ELSE
                    IF CPST-OCTET NOT = 0
                        MOVE 5 TO CPST-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF CPST-STATUS = 0
                MOVE LOW-VALUES TO CPST-VALUE
                IF CPST-LENGTH > 0
                    MOVE CPST-F-P1-TEXT(1:CPST-LENGTH)
                        TO CPST-VALUE(1:CPST-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
CPST-SET-P1.
    PERFORM CPST-CHECK
    IF CPST-STATUS = 0
        IF CPST-LENGTH > CPST-F-P1-WIDTH
            MOVE 4 TO CPST-STATUS
        ELSE
            PERFORM VARYING CPST-INDEX FROM 1 BY 1
                UNTIL CPST-INDEX > CPST-LENGTH
                    OR CPST-STATUS NOT = 0
                COMPUTE CPST-OCTET =
                    FUNCTION ORD(CPST-VALUE(CPST-INDEX:1)) - 1
                END-COMPUTE
                IF CPST-OCTET < 32 OR CPST-OCTET > 126
                    MOVE 5 TO CPST-STATUS
                END-IF
            END-PERFORM
            IF CPST-STATUS = 0
                MOVE LOW-VALUES TO CPST-F-P1-TEXT
                IF CPST-LENGTH > 0
                    MOVE CPST-VALUE(1:CPST-LENGTH)
                        TO CPST-F-P1-TEXT(1:CPST-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(CPST-LENGTH, 256) + 1)
                    TO CPST-F-P1-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(CPST-LENGTH / 256) + 1)
                    TO CPST-F-P1-LEN-HI
            END-IF
        END-IF
    END-IF.
CPST-GET-P2.
    PERFORM CPST-CHECK
    IF CPST-STATUS = 0
        COMPUTE CPST-LENGTH =
            FUNCTION ORD(CPST-F-P2-LEN-LO) - 1 +
            256 * (FUNCTION ORD(CPST-F-P2-LEN-HI) - 1)
        END-COMPUTE
        IF CPST-LENGTH > CPST-F-P2-WIDTH
            MOVE 5 TO CPST-STATUS
        ELSE
            PERFORM VARYING CPST-INDEX FROM 1 BY 1
                UNTIL CPST-INDEX > CPST-F-P2-WIDTH
                    OR CPST-STATUS NOT = 0
                COMPUTE CPST-OCTET =
                    FUNCTION ORD(CPST-F-P2-TEXT(CPST-INDEX:1)) - 1
                END-COMPUTE
                IF CPST-INDEX <= CPST-LENGTH
                    IF CPST-OCTET < 32 OR CPST-OCTET > 126
                        MOVE 5 TO CPST-STATUS
                    END-IF
                ELSE
                    IF CPST-OCTET NOT = 0
                        MOVE 5 TO CPST-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF CPST-STATUS = 0
                MOVE LOW-VALUES TO CPST-VALUE
                IF CPST-LENGTH > 0
                    MOVE CPST-F-P2-TEXT(1:CPST-LENGTH)
                        TO CPST-VALUE(1:CPST-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
CPST-SET-P2.
    PERFORM CPST-CHECK
    IF CPST-STATUS = 0
        IF CPST-LENGTH > CPST-F-P2-WIDTH
            MOVE 4 TO CPST-STATUS
        ELSE
            PERFORM VARYING CPST-INDEX FROM 1 BY 1
                UNTIL CPST-INDEX > CPST-LENGTH
                    OR CPST-STATUS NOT = 0
                COMPUTE CPST-OCTET =
                    FUNCTION ORD(CPST-VALUE(CPST-INDEX:1)) - 1
                END-COMPUTE
                IF CPST-OCTET < 32 OR CPST-OCTET > 126
                    MOVE 5 TO CPST-STATUS
                END-IF
            END-PERFORM
            IF CPST-STATUS = 0
                MOVE LOW-VALUES TO CPST-F-P2-TEXT
                IF CPST-LENGTH > 0
                    MOVE CPST-VALUE(1:CPST-LENGTH)
                        TO CPST-F-P2-TEXT(1:CPST-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(CPST-LENGTH, 256) + 1)
                    TO CPST-F-P2-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(CPST-LENGTH / 256) + 1)
                    TO CPST-F-P2-LEN-HI
            END-IF
        END-IF
    END-IF.
CPST-GET-P3.
    PERFORM CPST-CHECK
    IF CPST-STATUS = 0
        COMPUTE CPST-LENGTH =
            FUNCTION ORD(CPST-F-P3-LEN-LO) - 1 +
            256 * (FUNCTION ORD(CPST-F-P3-LEN-HI) - 1)
        END-COMPUTE
        IF CPST-LENGTH > CPST-F-P3-WIDTH
            MOVE 5 TO CPST-STATUS
        ELSE
            PERFORM VARYING CPST-INDEX FROM 1 BY 1
                UNTIL CPST-INDEX > CPST-F-P3-WIDTH
                    OR CPST-STATUS NOT = 0
                COMPUTE CPST-OCTET =
                    FUNCTION ORD(CPST-F-P3-TEXT(CPST-INDEX:1)) - 1
                END-COMPUTE
                IF CPST-INDEX <= CPST-LENGTH
                    IF CPST-OCTET < 32 OR CPST-OCTET > 126
                        MOVE 5 TO CPST-STATUS
                    END-IF
                ELSE
                    IF CPST-OCTET NOT = 0
                        MOVE 5 TO CPST-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF CPST-STATUS = 0
                MOVE LOW-VALUES TO CPST-VALUE
                IF CPST-LENGTH > 0
                    MOVE CPST-F-P3-TEXT(1:CPST-LENGTH)
                        TO CPST-VALUE(1:CPST-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
CPST-SET-P3.
    PERFORM CPST-CHECK
    IF CPST-STATUS = 0
        IF CPST-LENGTH > CPST-F-P3-WIDTH
            MOVE 4 TO CPST-STATUS
        ELSE
            PERFORM VARYING CPST-INDEX FROM 1 BY 1
                UNTIL CPST-INDEX > CPST-LENGTH
                    OR CPST-STATUS NOT = 0
                COMPUTE CPST-OCTET =
                    FUNCTION ORD(CPST-VALUE(CPST-INDEX:1)) - 1
                END-COMPUTE
                IF CPST-OCTET < 32 OR CPST-OCTET > 126
                    MOVE 5 TO CPST-STATUS
                END-IF
            END-PERFORM
            IF CPST-STATUS = 0
                MOVE LOW-VALUES TO CPST-F-P3-TEXT
                IF CPST-LENGTH > 0
                    MOVE CPST-VALUE(1:CPST-LENGTH)
                        TO CPST-F-P3-TEXT(1:CPST-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(CPST-LENGTH, 256) + 1)
                    TO CPST-F-P3-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(CPST-LENGTH / 256) + 1)
                    TO CPST-F-P3-LEN-HI
            END-IF
        END-IF
    END-IF.
CPST-GET-RESULT.
    PERFORM CPST-CHECK
    IF CPST-STATUS = 0
        COMPUTE CPST-LENGTH =
            FUNCTION ORD(CPST-F-RESULT-LEN-LO) - 1 +
            256 * (FUNCTION ORD(CPST-F-RESULT-LEN-HI) - 1)
        END-COMPUTE
        IF CPST-LENGTH > CPST-F-RESULT-WIDTH
            MOVE 5 TO CPST-STATUS
        ELSE
            PERFORM VARYING CPST-INDEX FROM 1 BY 1
                UNTIL CPST-INDEX > CPST-F-RESULT-WIDTH
                    OR CPST-STATUS NOT = 0
                COMPUTE CPST-OCTET =
                    FUNCTION ORD(CPST-F-RESULT-TEXT(CPST-INDEX:1)) - 1
                END-COMPUTE
                IF CPST-INDEX <= CPST-LENGTH
                    IF CPST-OCTET < 32 OR CPST-OCTET > 126
                        MOVE 5 TO CPST-STATUS
                    END-IF
                ELSE
                    IF CPST-OCTET NOT = 0
                        MOVE 5 TO CPST-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF CPST-STATUS = 0
                MOVE LOW-VALUES TO CPST-VALUE
                IF CPST-LENGTH > 0
                    MOVE CPST-F-RESULT-TEXT(1:CPST-LENGTH)
                        TO CPST-VALUE(1:CPST-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
CPST-SET-RESULT.
    PERFORM CPST-CHECK
    IF CPST-STATUS = 0
        IF CPST-LENGTH > CPST-F-RESULT-WIDTH
            MOVE 4 TO CPST-STATUS
        ELSE
            PERFORM VARYING CPST-INDEX FROM 1 BY 1
                UNTIL CPST-INDEX > CPST-LENGTH
                    OR CPST-STATUS NOT = 0
                COMPUTE CPST-OCTET =
                    FUNCTION ORD(CPST-VALUE(CPST-INDEX:1)) - 1
                END-COMPUTE
                IF CPST-OCTET < 32 OR CPST-OCTET > 126
                    MOVE 5 TO CPST-STATUS
                END-IF
            END-PERFORM
            IF CPST-STATUS = 0
                MOVE LOW-VALUES TO CPST-F-RESULT-TEXT
                IF CPST-LENGTH > 0
                    MOVE CPST-VALUE(1:CPST-LENGTH)
                        TO CPST-F-RESULT-TEXT(1:CPST-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(CPST-LENGTH, 256) + 1)
                    TO CPST-F-RESULT-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(CPST-LENGTH / 256) + 1)
                    TO CPST-F-RESULT-LEN-HI
            END-IF
        END-IF
    END-IF.

CPST-FRAME-INIT.
    MOVE CPST-EXPECTED-CONTRACT TO CPST-CONTRACT
    PERFORM CPST-INIT.
CPST-CALL.
    CALL STATIC "l400_service_cobol_call_v1"
        USING BY REFERENCE CPST-HOST CPST-FRAME
            CPST-FRAME-LENGTH
        RETURNING CPST-STATUS
    END-CALL.
